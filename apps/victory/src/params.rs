//! The game's parameter table (GTA VI 1.0.2.1): render tunables looked up by name
//! hash (atStringHash) from per-frame code, read through `param_get_float`
//! (RVA 0x1b89c10), `param_get_int` (0x1b89e10) and `param_get_vector`
//! (0x1b89d10); 229 lookups in six functions, two of them reading 71 each.
//!
//! The global at RVA 0x8d47520 points to the tables: floats `[groups: u32] @0`,
//! `[group array] @8`; ints `@0x20 / @0x28`. A group is 144 bytes: 16 control bytes
//! (a slot is in use when its byte's high bit is clear), then 16 slots of
//! `{ hash: u32, value: f32 | i32 }`. (From the getters' code; layout of an
//! open-addressing table with 16-wide groups.)
//!
//! Opt-in, both off by default:
//! - `VICTORY_PARAM_DUMP=1`: every float and int parameter (hash, value) is written
//!   to `params-<time>.txt` in the data folder, 60 and 180 s after start.
//! - `VICTORY_PARAMS=0xHASH=value,...`: those parameters are set to those values
//!   and set again every half second (a value with a `.` is a float, else an int;
//!   a parameter not in the table is left alone).
//!
//! Memory is read and written through `ReadProcessMemory`/`WriteProcessMemory`
//! on this process, so a table that moves while it is read fails the read
//! instead of the game.

use std::ffi::c_void;
use std::time::Duration;

const TABLE_RVA: usize = 0x8d4_7520;
const GROUP: usize = 144;
const SLOTS: usize = 16;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn ReadProcessMemory(process: *mut c_void, at: *const c_void, to: *mut c_void, len: usize, read: *mut usize) -> i32;
    fn WriteProcessMemory(process: *mut c_void, at: *mut c_void, from: *const c_void, len: usize, written: *mut usize) -> i32;
}

fn read<T: Copy + Default>(at: usize) -> Option<T> {
    let mut value = T::default();
    let mut got = 0usize;
    // SAFETY: the system checks the address; a failed read returns 0.
    let ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), at as *const c_void, (&raw mut value).cast(), size_of::<T>(), &mut got)
    };
    (ok != 0 && got == size_of::<T>()).then_some(value)
}

fn write<T: Copy>(at: usize, value: T) -> bool {
    let mut put = 0usize;
    // SAFETY: as `read`; the address is a slot's value the lookup just found.
    let ok = unsafe {
        WriteProcessMemory(GetCurrentProcess(), at as *mut c_void, (&raw const value).cast(), size_of::<T>(), &mut put)
    };
    ok != 0 && put == size_of::<T>()
}

/// A parameter: which table, its hash, its value's bits, where the value lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Entry {
    pub float: bool,
    pub hash: u32,
    pub bits: u32,
    pub at: usize,
}

/// Every parameter in use, from the tables at `tables` (the global's value).
fn entries(tables: usize) -> Vec<Entry> {
    let mut out = Vec::new();
    for (float, offset) in [(true, 0usize), (false, 0x20)] {
        let Some(groups) = read::<u32>(tables + offset) else { continue };
        let Some(base) = read::<usize>(tables + offset + 8) else { continue };
        if groups == 0 || groups > 1 << 16 || base == 0 {
            continue;
        }
        for g in 0..groups as usize {
            let group = base + g * GROUP;
            let Some(control) = read::<[u8; SLOTS]>(group) else { break };
            for (slot, byte) in control.iter().enumerate() {
                if byte & 0x80 != 0 {
                    continue;
                }
                let at = group + SLOTS + slot * 8;
                if let Some([hash, bits]) = read::<[u32; 2]>(at) {
                    out.push(Entry { float, hash, bits, at: at + 4 });
                }
            }
        }
    }
    out
}

/// `VICTORY_PARAMS`: (hash, float?, bits) for each `0xHASH=value`.
pub(crate) fn parse_overrides(text: &str) -> Vec<(u32, bool, u32)> {
    text.split(',')
        .filter_map(|item| {
            let (hash, value) = item.trim().split_once('=')?;
            let hash = u32::from_str_radix(hash.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok()?;
            let value = value.trim();
            if value.contains('.') {
                value.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| (hash, true, v.to_bits()))
            } else {
                value.parse::<i32>().ok().map(|v| (hash, false, v as u32))
            }
        })
        .collect()
}

/// Starts the dump and the overrides, if asked, for the image at `base` (build
/// 1.0.2.1 only: `known_build`).
pub(crate) fn start(base: usize, known_build: bool) {
    let dump = std::env::var("VICTORY_PARAM_DUMP").is_ok_and(|v| v.trim() == "1");
    let overrides = parse_overrides(&std::env::var("VICTORY_PARAMS").unwrap_or_default());
    if !dump && overrides.is_empty() {
        return;
    }
    if !known_build {
        eprintln!("VIctory: VICTORY_PARAM_DUMP / VICTORY_PARAMS: not this game build; left off");
        return;
    }
    let data = std::env::var_os("VICTORY_DATA_DIR").map(std::path::PathBuf::from);
    let _ = std::thread::Builder::new().name("victory-params".into()).spawn(move || {
        let started = std::time::Instant::now();
        let mut dumped = [false, false];
        let mut applied: std::collections::HashSet<u32> = std::collections::HashSet::new();
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(tables) = read::<usize>(base + TABLE_RVA).filter(|&t| t != 0) else { continue };
            let all = entries(tables);
            for &(hash, float, bits) in &overrides {
                if let Some(e) = all.iter().find(|e| e.hash == hash && e.float == float) {
                    if e.bits != bits && write(e.at, bits) && applied.insert(hash) {
                        let was = if float { f32::from_bits(e.bits).to_string() } else { (e.bits as i32).to_string() };
                        let now = if float { f32::from_bits(bits).to_string() } else { (bits as i32).to_string() };
                        eprintln!("VIctory: parameter {hash:#010x} set to {now} (was {was}) (VICTORY_PARAMS)");
                    }
                }
            }
            for (i, at) in [60u64, 180].into_iter().enumerate() {
                if dump && !dumped[i] && started.elapsed() >= Duration::from_secs(at) && !all.is_empty() {
                    dumped[i] = true;
                    let mut text = format!("# parameter table after {at} s: {} entries (table, hash, value)\n", all.len());
                    let mut sorted = all.clone();
                    sorted.sort_by_key(|e| (!e.float, e.hash));
                    for e in sorted {
                        if e.float {
                            text.push_str(&format!("float {:#010x} {}\n", e.hash, f32::from_bits(e.bits)));
                        } else {
                            text.push_str(&format!("int   {:#010x} {}\n", e.hash, e.bits as i32));
                        }
                    }
                    let file = data.clone().unwrap_or_default().join(format!("params-{at}s.txt"));
                    match std::fs::write(&file, text) {
                        Ok(()) => eprintln!("VIctory: parameter table ({} entries) written to {}", all.len(), file.display()),
                        Err(e) => eprintln!("VIctory: parameter table not written to {}: {e}", file.display()),
                    }
                }
            }
            if overrides.is_empty() && dumped.iter().all(|d| *d) {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_parse_as_floats_or_ints() {
        let o = parse_overrides("0x1A2B3C4D=0.5, 0X00000010=3, bad, 0x11=x, 12345678=2.0");
        assert_eq!(o, [(0x1a2b3c4d, true, 0.5f32.to_bits()), (0x10, false, 3), (0x1234_5678, true, 2.0f32.to_bits())]);
    }

    /// A table laid out as the getters read it (one group of 16 slots, two in use).
    #[test]
    fn entries_are_read_from_groups_of_sixteen() {
        let mut group = vec![0u8; GROUP];
        group[..SLOTS].fill(0x80);
        group[3] = 0x11;
        group[9] = 0x22;
        let put = |g: &mut Vec<u8>, slot: usize, hash: u32, bits: u32| {
            let at = SLOTS + slot * 8;
            g[at..at + 4].copy_from_slice(&hash.to_le_bytes());
            g[at + 4..at + 8].copy_from_slice(&bits.to_le_bytes());
        };
        put(&mut group, 3, 0xAAAA_0011, 1.0f32.to_bits());
        put(&mut group, 9, 0xBBBB_0022, 250.0f32.to_bits());
        let mut tables = vec![0u8; 0x30];
        tables[0..4].copy_from_slice(&1u32.to_le_bytes());
        tables[8..16].copy_from_slice(&(group.as_ptr() as usize).to_le_bytes());
        let found = entries(tables.as_ptr() as usize);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].hash, f32::from_bits(found[0].bits)), (0xAAAA_0011, 1.0));
        assert_eq!((found[1].hash, f32::from_bits(found[1].bits)), (0xBBBB_0022, 250.0));
        assert!(found.iter().all(|e| e.float));
    }
}
