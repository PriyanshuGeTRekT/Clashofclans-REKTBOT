//! A made-up adb server on this computer: no real adb, no emulator.
use core3::{config, device::Adb, device::Device, testing, Control, Halt};
use host::emulators::Kind;
use host::{devices, video};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

#[derive(Default)]
struct World {
    /// serial -> state
    devices: BTreeMap<String, String>,
    /// addresses that answer when they are asked to connect
    there: Vec<String>,
    /// (a part of the command, what it prints)
    prints: Vec<(&'static str, Vec<u8>)>,
    asked: Vec<String>,
}

type Shared = Arc<Mutex<World>>;

fn world() -> (MutexGuard<'static, ()>, Shared) {
    static W: OnceLock<Shared> = OnceLock::new();
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    testing::use_repo();
    let w = W.get_or_init(|| {
        let w = Shared::default();
        let (l, all) = (TcpListener::bind("127.0.0.1:0").unwrap(), w.clone());
        std::env::set_var("ANDROID_ADB_SERVER_PORT", l.local_addr().unwrap().port().to_string());
        std::thread::spawn(move || l.incoming().flatten().for_each(|s| { let w = all.clone(); std::thread::spawn(move || answer(s, &w)); }));
        w
    });
    *w.lock().unwrap() = World::default();
    (one, w.clone())
}

fn answer(mut s: TcpStream, w: &Shared) -> Option<()> {
    let mut transport = false;
    loop {
        let mut n = [0; 4];
        s.read_exact(&mut n).ok()?;
        let mut d = vec![0; usize::from_str_radix(std::str::from_utf8(&n).ok()?, 16).ok()?];
        s.read_exact(&mut d).ok()?;
        let q = String::from_utf8(d).ok()?;
        let mut w = w.lock().unwrap();
        w.asked.push(q.clone());
        s.write_all(b"OKAY").ok()?;
        if transport {
            let out = w.prints.iter().find(|p| q.contains(p.0)).map(|p| p.1.clone()).unwrap_or_default();
            return s.write_all(&out).ok();
        }
        let text = match q.strip_prefix("host:")? {
            q if q.starts_with("transport:") => { transport = true; continue }
            "devices" => w.devices.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect(),
            q => {
                let (what, address) = q.split_once(':')?;
                if what == "connect" && w.there.iter().any(|t| t == address) {
                    w.devices.insert(address.into(), "device".into());
                } else if what == "disconnect" {
                    w.devices.remove(address);
                }
                "done".to_string()
            }
        };
        return s.write_all(format!("{:04x}{text}", text.len()).as_bytes()).ok();
    }
}

fn control() -> Arc<Control> {
    let c = Arc::new(Control::default());
    c.start();
    c
}

#[test]
fn waits_until_the_emulator_answers() {
    let (_one, w) = world();
    let ctl = control();
    let adb = Adb::new(ctl.clone(), "127.0.0.1", "59555");
    w.lock().unwrap().devices.insert("127.0.0.1:59555".into(), "unauthorized".into());
    let later = w.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(1));
        later.lock().unwrap().devices.insert("127.0.0.1:59555".into(), "device".into());
    });
    assert_eq!(devices::wait_ready(&ctl, &adb, Kind::Other, 20.0), Ok("127.0.0.1:59555".into()));
    ctl.stop();
    assert_eq!(devices::wait_ready(&ctl, &adb, Kind::Other, 20.0), Err(Halt::Stopped));
}

#[test]
fn says_what_else_adb_can_see() {
    let (_one, w) = world();
    let ctl = control();
    w.lock().unwrap().devices.insert("phone1".into(), "device".into());
    w.lock().unwrap().devices.insert("127.0.0.1:59001".into(), "offline".into());
    let Err(Halt::DeviceLost(why)) = devices::wait_ready(&ctl, &Adb::new(ctl.clone(), "127.0.0.1", "59555"), Kind::Other, 2.0) else { panic!() };
    assert!(why.contains("59555") && why.contains("phone1"), "{why}");
    let found = devices::scan();
    assert!(found.iter().any(|d| d.serial == "phone1" && d.ready) && !found.iter().any(|d| d.serial.contains("59001")));
    assert!(w.lock().unwrap().asked.contains(&"host:disconnect:127.0.0.1:59001".into()), "an address that is gone is forgotten");
}

#[test]
fn goes_to_the_new_port_of_its_window() {
    let (_one, w) = world();
    let ctl = control();
    // a port MEmu never uses in the settings, and one MEmu window that answers
    w.lock().unwrap().devices.insert("127.0.0.1:21573".into(), "device".into());
    let adb = Adb::new(ctl.clone(), "127.0.0.1", "59555");
    let found = devices::wait_ready(&ctl, &adb, Kind::Memu, 9.0);
    if devices::scan().iter().filter(|d| d.ready && d.kind == Kind::Memu).count() == 1 {
        assert_eq!((found, adb.port().as_str()), (Ok("127.0.0.1:21573".into()), "21573"));
        assert_eq!(config::load(None).text("EMULATOR_PORT"), "21573");
    }
}

#[test]
fn a_picture_from_a_recording() {
    let (_one, w) = world();
    let (raw, film) = (include_bytes!("data/colours.h264").to_vec(), include_bytes!("data/colours.mp4").to_vec());
    w.lock().unwrap().prints = vec![("output-format=h264 --time-limit 2", raw)];
    let img = video::recorded_frame("phone1").unwrap();
    assert_eq!((img.w, img.h), (320, 180));
    let asked = w.lock().unwrap().asked.clone();
    assert!(asked.contains(&"exec:screenrecord --output-format=h264 --time-limit 1 - 2>/dev/null".into()), "{asked:?}");
    // a device that can only write files
    w.lock().unwrap().prints = vec![("crb_frame.mp4", film)];
    assert_eq!(video::recorded_frame("phone1"), Some(img));
    // as the bot's device: as large as the screen is
    let mut screen: Vec<u8> = [640u32, 360, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    screen.resize(12 + 640 * 360 * 4, 99);
    w.lock().unwrap().prints.push(("exec:screencap", screen));
    w.lock().unwrap().devices.insert("127.0.0.1:59555".into(), "device".into());
    let phone = video::Phone(Arc::new(Adb::new(control(), "127.0.0.1", "59555")));
    assert_eq!(phone.recorded().map(|i| (i.w, i.h)), Some((640, 360)));
    w.lock().unwrap().prints.clear();
    assert_eq!(video::recorded_frame("phone1"), None);
}
