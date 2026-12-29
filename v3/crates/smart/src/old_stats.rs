//! Reads the tables of an older version's community-stats.sqlite3: just enough of the SQLite file format for a small,
//! closed file. The file itself is never changed.
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Null,
    Int(i64),
    Text(String),
    Other,
}

impl Cell {
    pub fn text(&self) -> Option<&str> {
        match self {
            Cell::Text(s) => Some(s),
            _ => None,
        }
    }
}

struct File {
    d: Vec<u8>,
    page: usize,
    usable: usize,
}

fn big(d: &[u8], at: usize, n: usize) -> Option<u64> {
    Some(d.get(at..at.checked_add(n)?)?.iter().fold(0, |v, b| v << 8 | *b as u64))
}

/// A number of 1 to 9 bytes; moves `at` behind it.
fn varint(d: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..9 {
        let b = *d.get(*at)?;
        *at += 1;
        if i == 8 {
            return Some(v << 8 | b as u64);
        }
        v = v << 7 | (b & 0x7f) as u64;
        if b < 0x80 {
            break;
        }
    }
    Some(v)
}

fn record(d: &[u8]) -> Option<Vec<Cell>> {
    let mut head = 0;
    let head_size = varint(d, &mut head)? as usize;
    let (mut at, mut out) = (head_size, vec![]);
    while head < head_size {
        let kind = varint(d, &mut head)?;
        let size = match kind {
            0 | 8 | 9 => 0,
            1..=4 => kind as usize,
            5 => 6,
            6 | 7 => 8,
            _ => (kind.checked_sub(12)? / 2) as usize,
        };
        let raw = d.get(at..at.checked_add(size)?)?;
        at += size;
        out.push(match kind {
            0 => Cell::Null,
            1..=6 => {
                let empty = 64 - 8 * size as u32;
                Cell::Int((big(raw, 0, size)? << empty) as i64 >> empty)
            }
            8 | 9 => Cell::Int(kind as i64 - 8),
            k if k >= 13 && k % 2 == 1 => Cell::Text(String::from_utf8(raw.to_vec()).ok()?),
            _ => Cell::Other,
        });
    }
    Some(out)
}

impl File {
    /// All rows below a page of a table. Rows that don't fit on one page are left out: ours are short.
    fn rows(&self, page: u64, depth: usize, out: &mut Vec<Vec<Cell>>) -> Option<()> {
        let start = (page as usize).checked_sub(1)?.checked_mul(self.page)?;
        let d = self.d.get(start..start + self.page)?;
        let head = if page == 1 { 100 } else { 0 };
        let (kind, cells) = (*d.get(head)?, big(d, head + 3, 2)? as usize);
        let first = head + if kind == 5 { 12 } else { 8 };
        for i in 0..cells {
            let mut at = big(d, first + 2 * i, 2)? as usize;
            if kind == 5 && depth < 20 {
                self.rows(big(d, at, 4)?, depth + 1, out)?;
            } else if kind == 13 {
                let size = varint(d, &mut at)? as usize;
                varint(d, &mut at)?;
                if size <= self.usable - 35 {
                    out.push(record(d.get(at..at + size)?)?);
                }
            } else {
                return None;
            }
        }
        if kind == 5 {
            self.rows(big(d, head + 8, 4)?, depth + 1, out)?;
        }
        Some(())
    }

    fn table(&self, name: &str) -> Option<Vec<Vec<Cell>>> {
        let (mut all, mut rows) = (vec![], vec![]);
        self.rows(1, 0, &mut all)?;
        let root = all.iter().find(|r| r.first().and_then(Cell::text) == Some("table") && r.get(1).and_then(Cell::text) == Some(name))?;
        let Cell::Int(root) = root.get(3)? else { return None };
        self.rows(*root as u64, 0, &mut rows)?;
        Some(rows)
    }
}

/// The rows of some tables. None when this is no such file, or when a program was cut off while it wrote to it.
pub fn tables<const N: usize>(path: &Path, names: [&str; N]) -> Option<[Vec<Vec<Cell>>; N]> {
    let beside = |end: &str| {
        let mut p = path.as_os_str().to_owned();
        p.push(end);
        std::fs::metadata(p).is_ok_and(|m| m.len() > 0)
    };
    let d = std::fs::read(path).ok()?;
    if !d.starts_with(b"SQLite format 3\0") || big(&d, 56, 4)? != 1 || beside("-journal") || beside("-wal") {
        return None;
    }
    let page = match big(&d, 16, 2)? as usize {
        1 => 65536,
        n => n,
    };
    let usable = page.checked_sub(d[20] as usize).filter(|u| *u >= 480)?;
    let f = File { page, usable, d };
    let found: Vec<_> = names.iter().map(|n| f.table(n)).collect::<Option<_>>()?;
    found.try_into().ok()
}
