//! Softbuffer implementation using Core Animation.
//!
//! Changed for Clash Rekt Bot. The original makes a new picture of the whole window for every change, so everything is
//! drawn again each time, and Core Animation converts every pixel to the colours of the display on the processor. Here
//! the pixels stay (`age` is 1, so only what changed is drawn), the changed parts are copied to an IOSurface, and the
//! graphics chip does the rest.
use crate::backend_interface::*;
use crate::error::InitError;
use crate::{util, Rect, SoftBufferError};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass, MainThreadMarker, Message};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGColorSpace};
use objc2_io_surface::{
    kIOSurfaceBytesPerElement, kIOSurfaceColorSpace, kIOSurfaceHeight, kIOSurfacePixelFormat,
    kIOSurfaceWidth, IOSurfaceLockOptions, IOSurfaceRef,
};
use objc2_foundation::{
    ns_string, NSDictionary, NSKeyValueChangeKey, NSKeyValueChangeNewKey,
    NSKeyValueObservingOptions, NSNumber, NSObject, NSObjectNSKeyValueObserverRegistration,
    NSString, NSValue,
};
use objc2_quartz_core::{kCAGravityTopLeft, CALayer, CATransaction};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};

use std::ffi::c_void;
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::ops::Deref;
use std::ptr;

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "SoftbufferObserver"]
    #[ivars = SendCALayer]
    #[derive(Debug)]
    struct Observer;

    /// NSKeyValueObserving
    impl Observer {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            key_path: Option<&NSString>,
            _object: Option<&AnyObject>,
            change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _context: *mut c_void,
        ) {
            self.update(key_path, change);
        }
    }
);

impl Observer {
    fn new(layer: &CALayer) -> Retained<Self> {
        let this = Self::alloc().set_ivars(SendCALayer(layer.retain()));
        unsafe { msg_send![super(this), init] }
    }

    fn update(
        &self,
        key_path: Option<&NSString>,
        change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
    ) {
        let layer = self.ivars();

        let change =
            change.expect("requested a change dictionary in `addObserver`, but none was provided");
        let new = change
            .objectForKey(unsafe { NSKeyValueChangeNewKey })
            .expect("requested change dictionary did not contain `NSKeyValueChangeNewKey`");

        // NOTE: Setting these values usually causes a quarter second animation to occur, which is
        // undesirable.
        //
        // However, since we're setting them inside an observer, there already is a transaction
        // ongoing, and as such we don't need to wrap this in a `CATransaction` ourselves.

        if key_path == Some(ns_string!("contentsScale")) {
            let new = new.downcast::<NSNumber>().unwrap();
            let scale_factor = new.as_cgfloat();

            // Set the scale factor of the layer to match the root layer when it changes (e.g. if
            // moved to a different monitor, or monitor settings changed).
            layer.setContentsScale(scale_factor);
        } else if key_path == Some(ns_string!("bounds")) {
            let new = new.downcast::<NSValue>().unwrap();
            let bounds = new.get_rect().expect("new bounds value was not CGRect");

            // Set `bounds` and `position` so that the new layer is inside the superlayer.
            //
            // This differs from just setting the `bounds`, as it also takes into account any
            // translation that the superlayer may have that we'd want to preserve.
            layer.setFrame(bounds);
        } else {
            panic!("unknown observed keypath {key_path:?}");
        }
    }
}

/// A picture shared with the window server.
#[derive(Debug)]
struct Shared {
    surface: CFRetained<IOSurfaceRef>,
    /// Left, top, right, bottom of what is older here than in `pixels`.
    stale: Option<[usize; 4]>,
}

// SAFETY: An IOSurface is made to be used from several threads, even several programs; writing needs `&mut Shared`.
unsafe impl Send for Shared {}
// SAFETY: Same as above.
unsafe impl Sync for Shared {}

fn join(a: Option<[usize; 4]>, b: [usize; 4]) -> [usize; 4] {
    a.map_or(b, |a| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
}

impl Shared {
    fn new(width: usize, height: usize) -> Option<Self> {
        let n = |v: usize| CFNumber::new_i64(v as i64);
        let (w, h, four, bgra) = (n(width), n(height), n(4), n(u32::from_be_bytes(*b"BGRA") as usize));
        // SAFETY: These are constants of the system.
        let keys: [&CFString; 4] = unsafe {
            [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat]
        };
        let about = CFDictionary::<CFString, CFNumber>::from_slices(&keys, &[&w, &h, &four, &bgra]);
        // SAFETY: The dictionary has the keys and kinds of values that are asked for.
        let surface = unsafe { IOSurfaceRef::new(about.as_opaque()) }?;
        let colours = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).and_then(|c| c.property_list());
        if let Some(c) = colours {
            let c: &CFType = &c;
            // SAFETY: A property list of a colour space is what belongs under this key.
            unsafe { surface.set_value(kIOSurfaceColorSpace, c) };
        }
        Some(Self { surface, stale: Some([0, 0, width, height]) })
    }

    /// Bring this picture up to date.
    fn copy(&mut self, pixels: &[u32], width: usize) {
        let Some([left, top, right, bottom]) = self.stale.take() else { return };
        let (base, row) = (self.surface.base_address(), self.surface.bytes_per_row());
        // SAFETY: Nobody else writes to it, and it is unlocked below.
        unsafe { self.surface.lock(IOSurfaceLockOptions(0), ptr::null_mut()) };
        for y in top..bottom {
            // SAFETY: The surface has `height` rows of at least `width` pixels, and the part lies within.
            let to = unsafe {
                let start = base.as_ptr().cast::<u8>().add(y * row).cast::<u32>();
                std::slice::from_raw_parts_mut(start.add(left), right - left)
            };
            for (to, from) in to.iter_mut().zip(&pixels[y * width + left..y * width + right]) {
                *to = from | 0xff00_0000;
            }
        }
        // SAFETY: Locked above with the same options.
        unsafe { self.surface.unlock(IOSurfaceLockOptions(0), ptr::null_mut()) };
    }
}

#[derive(Debug)]
pub struct CGImpl<D, W> {
    /// Our layer.
    layer: SendCALayer,
    /// The layer that our layer was created from.
    ///
    /// Can also be retrieved from `layer.superlayer()`.
    root_layer: SendCALayer,
    observer: Retained<Observer>,
    /// What the window shows, kept from one frame to the next.
    pixels: util::PixelBuffer,
    /// Nothing was drawn into `pixels` yet.
    fresh: bool,
    /// The pictures Core Animation gets, in turn: one that is on the screen must not be changed.
    pool: Vec<Shared>,
    /// The width of the underlying buffer.
    width: usize,
    /// The height of the underlying buffer.
    height: usize,
    window_handle: W,
    _display: PhantomData<D>,
}

impl<D, W> Drop for CGImpl<D, W> {
    fn drop(&mut self) {
        // SAFETY: Registered in `new`, must be removed before the observer is deallocated.
        unsafe {
            self.root_layer
                .removeObserver_forKeyPath(&self.observer, ns_string!("contentsScale"));
            self.root_layer
                .removeObserver_forKeyPath(&self.observer, ns_string!("bounds"));
        }
    }
}

impl<D: HasDisplayHandle, W: HasWindowHandle> SurfaceInterface<D, W> for CGImpl<D, W> {
    type Context = D;
    type Buffer<'a>
        = BufferImpl<'a, D, W>
    where
        Self: 'a;

    fn new(window_src: W, _display: &D) -> Result<Self, InitError<W>> {
        // `NSView`/`UIView` can only be accessed from the main thread.
        let _mtm = MainThreadMarker::new().ok_or(SoftBufferError::PlatformError(
            Some("can only access Core Graphics handles from the main thread".to_string()),
            None,
        ))?;

        let root_layer = match window_src.window_handle()?.as_raw() {
            RawWindowHandle::AppKit(handle) => {
                // SAFETY: The pointer came from `WindowHandle`, which ensures that the
                // `AppKitWindowHandle` contains a valid pointer to an `NSView`.
                //
                // We use `NSObject` here to avoid importing `objc2-app-kit`.
                let view: &NSObject = unsafe { handle.ns_view.cast().as_ref() };

                // Force the view to become layer backed
                let _: () = unsafe { msg_send![view, setWantsLayer: Bool::YES] };

                // SAFETY: `-[NSView layer]` returns an optional `CALayer`
                let layer: Option<Retained<CALayer>> = unsafe { msg_send![view, layer] };
                layer.expect("failed making the view layer-backed")
            }
            RawWindowHandle::UiKit(handle) => {
                // SAFETY: The pointer came from `WindowHandle`, which ensures that the
                // `UiKitWindowHandle` contains a valid pointer to an `UIView`.
                //
                // We use `NSObject` here to avoid importing `objc2-ui-kit`.
                let view: &NSObject = unsafe { handle.ui_view.cast().as_ref() };

                // SAFETY: `-[UIView layer]` returns `CALayer`
                let layer: Retained<CALayer> = unsafe { msg_send![view, layer] };
                layer
            }
            _ => return Err(InitError::Unsupported(window_src)),
        };

        // Add a sublayer, to avoid interfering with the root layer, since setting the contents of
        // e.g. a view-controlled layer is brittle.
        let layer = CALayer::new();
        root_layer.addSublayer(&layer);

        // Set the anchor point and geometry. Softbuffer's uses a coordinate system with the origin
        // in the top-left corner.
        //
        // NOTE: This doesn't really matter unless we start modifying the `position` of our layer
        // ourselves, but it's nice to have in place.
        layer.setAnchorPoint(CGPoint::new(0.0, 0.0));
        layer.setGeometryFlipped(true);
        layer.setOpaque(true);

        // Do not use auto-resizing mask.
        //
        // This is done to work around a bug in macOS 14 and above, where views using auto layout
        // may end up setting fractional values as the bounds, and that in turn doesn't propagate
        // properly through the auto-resizing mask and with contents gravity.
        //
        // Instead, we keep the bounds of the layer in sync with the root layer using an observer,
        // see below.
        //
        // layer.setAutoresizingMask(kCALayerHeightSizable | kCALayerWidthSizable);

        let observer = Observer::new(&layer);
        // Observe changes to the root layer's bounds and scale factor, and apply them to our layer.
        //
        // The previous implementation updated the scale factor inside `resize`, but this works
        // poorly with transactions, and is generally inefficient. Instead, we update the scale
        // factor only when needed because the super layer's scale factor changed.
        //
        // Note that inherent in this is an explicit design decision: We control the `bounds` and
        // `contentsScale` of the layer directly, and instead let the `resize` call that the user
        // controls only be the size of the underlying buffer.
        //
        // SAFETY: Observer deregistered in `Drop` before the observer object is deallocated.
        unsafe {
            root_layer.addObserver_forKeyPath_options_context(
                &observer,
                ns_string!("contentsScale"),
                NSKeyValueObservingOptions::New | NSKeyValueObservingOptions::Initial,
                ptr::null_mut(),
            );
            root_layer.addObserver_forKeyPath_options_context(
                &observer,
                ns_string!("bounds"),
                NSKeyValueObservingOptions::New | NSKeyValueObservingOptions::Initial,
                ptr::null_mut(),
            );
        }

        // Set the content so that it is placed in the top-left corner if it does not have the same
        // size as the surface itself.
        //
        // TODO(madsmtm): Consider changing this to `kCAGravityResize` to stretch the content if
        // resized to something that doesn't fit, see #177.
        layer.setContentsGravity(unsafe { kCAGravityTopLeft });

        // Grab initial width and height from the layer (whose properties have just been initialized
        // by the observer using `NSKeyValueObservingOptionInitial`).
        let size = layer.bounds().size;
        let scale_factor = layer.contentsScale();
        let width = (size.width * scale_factor) as usize;
        let height = (size.height * scale_factor) as usize;

        Ok(Self {
            layer: SendCALayer(layer),
            root_layer: SendCALayer(root_layer),
            observer,
            pixels: util::PixelBuffer(vec![0; width * height]),
            fresh: true,
            pool: vec![],
            width,
            height,
            _display: PhantomData,
            window_handle: window_src,
        })
    }

    #[inline]
    fn window(&self) -> &W {
        &self.window_handle
    }

    fn resize(&mut self, width: NonZeroU32, height: NonZeroU32) -> Result<(), SoftBufferError> {
        let new = (width.get() as usize, height.get() as usize);
        if new != (self.width, self.height) {
            (self.width, self.height) = new;
            self.pixels = util::PixelBuffer(vec![0; new.0 * new.1]);
            self.fresh = true;
            self.pool.clear();
        }
        Ok(())
    }

    fn buffer_mut(&mut self) -> Result<BufferImpl<'_, D, W>, SoftBufferError> {
        Ok(BufferImpl { imp: self })
    }
}

#[derive(Debug)]
pub struct BufferImpl<'a, D, W> {
    imp: &'a mut CGImpl<D, W>,
}

impl<D: HasDisplayHandle, W: HasWindowHandle> BufferInterface for BufferImpl<'_, D, W> {
    fn width(&self) -> NonZeroU32 {
        NonZeroU32::new(self.imp.width as u32).unwrap()
    }

    fn height(&self) -> NonZeroU32 {
        NonZeroU32::new(self.imp.height as u32).unwrap()
    }

    #[inline]
    fn pixels(&self) -> &[u32] {
        &self.imp.pixels
    }

    #[inline]
    fn pixels_mut(&mut self) -> &mut [u32] {
        &mut self.imp.pixels
    }

    fn age(&self) -> u8 {
        u8::from(!self.imp.fresh)
    }

    fn present(self) -> Result<(), SoftBufferError> {
        let all = Rect { x: 0, y: 0, width: self.width(), height: self.height() };
        self.present_with_damage(&[all])
    }

    fn present_with_damage(self, damage: &[Rect]) -> Result<(), SoftBufferError> {
        let imp = self.imp;
        let (w, h) = (imp.width, imp.height);
        imp.fresh = false;
        for r in damage {
            let (x, y) = (r.x as usize, r.y as usize);
            let part = [x.min(w), y.min(h), (x + r.width.get() as usize).min(w), (y + r.height.get() as usize).min(h)];
            if part[0] < part[2] && part[1] < part[3] {
                for s in &mut imp.pool {
                    s.stale = Some(join(s.stale, part));
                }
            }
        }
        // one that is free now; three are enough, and a fourth would only be needed while the display is asleep
        let free = imp.pool.iter().position(|s| s.stale.is_some() && !s.surface.is_in_use());
        let mut next = match free {
            Some(i) => imp.pool.remove(i),
            None if imp.pool.len() < 3 => Shared::new(w, h).ok_or(SoftBufferError::PlatformError(
                Some("no picture to share with the window server".to_string()),
                None,
            ))?,
            None => imp.pool.remove(0),
        };
        next.copy(&imp.pixels, w);

        // The CALayer has a default action associated with a change in the layer contents, causing
        // a quarter second fade transition to happen every time a new buffer is applied. This can
        // be avoided by wrapping the operation in a transaction and disabling all actions.
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: The contents is an `IOSurface`, which is a valid class for `contents`.
        unsafe {
            let surface: &AnyObject = &*ptr::from_ref::<IOSurfaceRef>(&next.surface).cast();
            imp.layer.setContents(Some(surface));
        }
        CATransaction::commit();
        imp.pool.push(next);
        Ok(())
    }
}

#[derive(Debug)]
struct SendCALayer(Retained<CALayer>);

// SAFETY: CALayer is dubiously thread safe, like most things in Core Animation.
// But since we make sure to do our changes within a CATransaction, it is
// _probably_ fine for us to use CALayer from different threads.
//
// See also:
// https://developer.apple.com/documentation/quartzcore/catransaction/1448267-lock?language=objc
// https://stackoverflow.com/questions/76250226/how-to-render-content-of-calayer-on-a-background-thread
unsafe impl Send for SendCALayer {}
// SAFETY: Same as above.
unsafe impl Sync for SendCALayer {}

impl Deref for SendCALayer {
    type Target = CALayer;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
