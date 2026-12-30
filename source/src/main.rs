// Mod Profiler by Robbier2713, https://github.com/Robbier2713/mod-profiler (made with the help of AI). Keep this credit in copies and changed versions.
// Mod Profiler: which mod takes how much of each frame. Samples the game's threads from outside; adds nothing to the game.
#![allow(non_snake_case, non_camel_case_types)]
use std::{collections::{BTreeMap, HashMap}, ffi::c_void, io::{Read, Seek, SeekFrom, Write}, time::{Duration, Instant}};
type H = *mut c_void;
#[repr(C)] struct PE32 { size: u32, usage: u32, pid: u32, heap: usize, module: u32, threads: u32, parent: u32, pri: i32, flags: u32, exe: [u16; 260] }
#[repr(C)] struct TE32 { size: u32, usage: u32, tid: u32, pid: u32, pri: i32, dpri: i32, flags: u32 }
#[repr(C)] #[derive(Clone, Copy)] struct MBI { base: u64, abase: u64, aprot: u32, part: u16, _p: u16, size: u64, state: u32, prot: u32, kind: u32, _q: u32 }
#[repr(C, align(16))] struct Ctx { b: [u8; 1232] }
#[link(name = "kernel32")] extern "system" {
    fn CreateToolhelp32Snapshot(f: u32, p: u32) -> H; fn Process32FirstW(h: H, e: *mut PE32) -> i32; fn Process32NextW(h: H, e: *mut PE32) -> i32;
    fn Thread32First(h: H, e: *mut TE32) -> i32; fn Thread32Next(h: H, e: *mut TE32) -> i32; fn CloseHandle(h: H) -> i32;
    fn OpenProcess(a: u32, i: i32, p: u32) -> H; fn OpenThread(a: u32, i: i32, t: u32) -> H;
    fn ReadProcessMemory(h: H, a: u64, b: *mut u8, n: usize, r: *mut usize) -> i32; fn VirtualQueryEx(h: H, a: u64, m: *mut MBI, n: usize) -> usize;
    fn SuspendThread(h: H) -> u32; fn ResumeThread(h: H) -> u32; fn GetThreadContext(h: H, c: *mut Ctx) -> i32;
    fn QueryThreadCycleTime(h: H, c: *mut u64) -> i32; fn GetThreadDescription(h: H, p: *mut *mut u16) -> i32; fn LocalFree(p: H) -> H;
    fn K32GetMappedFileNameW(h: H, a: u64, b: *mut u16, n: u32) -> u32; fn WaitForSingleObject(h: H, ms: u32) -> u32;
    fn GetProcessTimes(h: H, c: *mut u64, e: *mut u64, k: *mut u64, u: *mut u64) -> i32; fn GetSystemTimeAsFileTime(t: *mut u64);
    fn GetModuleHandleA(n: *const u8) -> *const u8; fn LoadLibraryA(n: *const u8) -> *const u8;
}
#[link(name = "user32")] extern "system" { fn GetForegroundWindow() -> H; fn GetWindowThreadProcessId(h: H, p: *mut u32) -> u32; }
#[link(name = "kernel32")] extern "system" { fn GetCurrentThread() -> H; fn SetThreadPriority(h: H, p: i32) -> i32; }
fn in_front(pid: u32) -> bool { unsafe { let mut p = 0; GetWindowThreadProcessId(GetForegroundWindow(), &mut p); p == pid } }
#[link(name = "winmm")] extern "system" { fn timeBeginPeriod(p: u32) -> u32; }

fn wstr(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]) }
fn find_pid(name: &str) -> Option<u32> { unsafe {
    let s = CreateToolhelp32Snapshot(2, 0); let mut e: PE32 = std::mem::zeroed(); e.size = std::mem::size_of::<PE32>() as u32;
    let mut r = None; let mut ok = Process32FirstW(s, &mut e);
    while ok != 0 { if wstr(&e.exe).eq_ignore_ascii_case(name) { r = Some(e.pid); } ok = Process32NextW(s, &mut e); }
    CloseHandle(s); r } }
fn thread_ids(pid: u32) -> Vec<u32> { unsafe {
    let s = CreateToolhelp32Snapshot(4, 0); let mut e: TE32 = std::mem::zeroed(); e.size = std::mem::size_of::<TE32>() as u32;
    let mut v = vec![]; let mut ok = Thread32First(s, &mut e);
    while ok != 0 { if e.pid == pid { v.push(e.tid); } ok = Thread32Next(s, &mut e); }
    CloseHandle(s); v } }

fn u16a(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes(x.try_into().unwrap())) }
fn u32a(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap())) }

struct Proc { h: H, pages: HashMap<u64, Option<Box<[u8]>>> }
impl Proc {
    fn read(&self, a: u64, n: usize) -> Option<Vec<u8>> { let mut v = vec![0u8; n]; let mut r = 0; unsafe { if ReadProcessMemory(self.h, a, v.as_mut_ptr(), n, &mut r) == 0 || r != n { return None; } } Some(v) }
    // Code and unwind tables don't change while we look, so they are read once per page.
    fn cached(&mut self, a: u64, n: usize) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(n); let mut at = a;
        while out.len() < n { let pg = at & !0xFFF; if !self.pages.contains_key(&pg) { let v = self.read(pg, 4096).map(|v| v.into_boxed_slice()); self.pages.insert(pg, v); }
            let p = self.pages[&pg].as_ref()?; let o = (at - pg) as usize; let k = (4096 - o).min(n - out.len()); out.extend_from_slice(&p[o..o + k]); at += k as u64; }
        Some(out) }
}
#[derive(PartialEq, Clone, Copy)] enum Kind { Mod, Loader, Game, System }
struct Module { base: u64, end: u64, name: String, kind: Kind, pdata: Vec<(u32, u32, u32)> }

const LOADERS: [&str; 6] = ["vise_core.dll", "vicehook.dll", "vicelua.asi", "vicejs.asi", "loader.dll", "vicemodsdk.asi"];
fn modules(p: &Proc, exe: &str) -> Vec<Module> {
    let mut v: Vec<Module> = vec![]; let mut paths: Vec<(u64, String)> = vec![]; let mut a = 0u64; let mut m: MBI = unsafe { std::mem::zeroed() };
    while unsafe { VirtualQueryEx(p.h, a, &mut m, std::mem::size_of::<MBI>()) } != 0 {
        let next = m.base + m.size; if next <= a { break; } a = next;
        if m.state != 0x1000 || m.base != m.abase || m.prot & 0x101 != 0 { continue; }
        let Some(hd) = p.read(m.base, 4096.min(m.size as usize)) else { continue };
        if &hd[..2] != b"MZ" { continue; }
        let pe = u32a(&hd, 0x3C) as usize; if pe + 24 + 144 > hd.len() || &hd[pe..pe + 4] != b"PE\0\0" || u16a(&hd, pe + 24) != 0x20B { continue; }
        let size = u32a(&hd, pe + 24 + 56) as u64; let (pr, ps) = (u32a(&hd, pe + 24 + 112 + 24), u32a(&hd, pe + 24 + 112 + 28));
        let mut path = String::new(); let mut buf = [0u16; 1024];
        if m.kind == 0x1000000 { let n = unsafe { K32GetMappedFileNameW(p.h, m.base, buf.as_mut_ptr(), 1024) }; path = String::from_utf16_lossy(&buf[..n as usize]); }
        let low = path.to_lowercase(); let file = path.rsplit('\\').next().unwrap_or("").to_string();
        let kind = if low.contains("\\mods\\") { if LOADERS.contains(&file.to_lowercase().as_str()) { Kind::Loader } else { Kind::Mod } }
            else if low.contains("\\windows\\") { Kind::System } else { Kind::Game };
        let mut pdata = vec![];
        if ps > 0 && ps < 64 << 20 { if let Some(t) = p.read(m.base + pr as u64, ps as usize) { for c in t.chunks_exact(12) { let b = u32a(c, 0); if b != 0 { pdata.push((b, u32a(c, 4), u32a(c, 8))); } } } }
        pdata.sort_unstable();
        paths.push((m.base, low.clone())); v.push(Module { base: m.base, end: m.base + size, name: if file.is_empty() { format!("image@{:x}", m.base) } else { file }, kind, pdata });
    }
    // Only the game's own mods folder counts: other tools (Windhawk, for one) have a "mods" folder too.
    if let Some(d) = paths.iter().find(|x| x.1.ends_with(&format!("\\{}", exe.to_lowercase()))).and_then(|x| x.1.rfind('\\').map(|i| format!("{}\\mods\\", &x.1[..i]))) {
        for m in v.iter_mut() { if (m.kind == Kind::Mod || m.kind == Kind::Loader) && !paths.iter().any(|x| x.0 == m.base && x.1.starts_with(&d)) { m.kind = Kind::System; } } }
    v.sort_by_key(|m| m.base); v }
fn module_at(ms: &[Module], a: u64) -> Option<usize> { let i = ms.partition_point(|m| m.base <= a); if i > 0 && a < ms[i - 1].end { Some(i - 1) } else { None } }
fn func_at(m: &Module, a: u64) -> Option<(u32, u32, u32)> { let r = (a - m.base) as u32; let i = m.pdata.partition_point(|f| f.0 <= r); if i > 0 && r < m.pdata[i - 1].1 { Some(m.pdata[i - 1]) } else { None } }

struct Stack { lo: u64, b: Vec<u8> }
impl Stack { fn q(&self, a: u64) -> Option<u64> { let o = a.checked_sub(self.lo)? as usize; self.b.get(o..o + 8).map(|x| u64::from_le_bytes(x.try_into().unwrap())) } }
// Is the innermost frame inside its function's ending? Then the prologue's undo has partly happened already.
fn epilogue(c: &[u8], r: &mut [u64; 16], s: &Stack) -> Option<u64> {
    let mut i = 0; let mut t = *r;
    if c.starts_with(&[0x48, 0x83, 0xC4]) { t[4] = t[4].wrapping_add(c[3] as i8 as i64 as u64); i = 4; } else if c.starts_with(&[0x48, 0x81, 0xC4]) { t[4] = t[4].wrapping_add(u32a(c, 3) as u64); i = 7; }
    loop { let (g, n) = match (c.get(i)?, c.get(i + 1)?) { (0x41, x @ 0x58..=0x5F) => ((x - 0x58 + 8) as usize, 2), (x @ 0x58..=0x5F, _) => ((x - 0x58) as usize, 1), _ => break }; t[g] = s.q(t[4])?; t[4] += 8; i += n; }
    if c[i] == 0xC3 || c[i] == 0xC2 || c[i..].starts_with(&[0xF3, 0xC3]) { let ip = s.q(t[4])?; t[4] += 8; *r = t; Some(ip) } else { None } }
fn unwind(p: &mut Proc, ms: &[Module], mut ip: u64, r: &mut [u64; 16], s: &Stack, exact: &mut bool) -> Vec<(u64, Option<usize>)> {
    let mut out = vec![];
    for depth in 0..160 {
        let mi = module_at(ms, ip); out.push((ip, mi));
        let look = if depth == 0 { ip } else { ip - 1 }; let mut done = None;
        if let Some(f) = mi.and_then(|i| func_at(&ms[i], look)) { let base = ms[mi.unwrap()].base;
            if depth == 0 { if let Some(c) = p.cached(ip, 32) { done = epilogue(&c, r, s); } }
            if done.is_none() {
                let mut f = f; let mut first = true;
                'chain: for _ in 0..32 {
                    if f.2 & 1 != 0 { let Some(x) = p.cached(base + (f.2 & !1) as u64, 12) else { break }; f = (u32a(&x, 0), u32a(&x, 4), u32a(&x, 8)); continue; }
                    let Some(h) = p.cached(base + f.2 as u64, 4) else { break }; let n = h[2] as usize; let Some(u) = p.cached(base + f.2 as u64, 4 + n * 2 + 16) else { break };
                    let off = if first { (look - base) as u32 - f.0.min((look - base) as u32) } else { u32::MAX }; let (fr, fo) = ((h[3] & 15) as usize, (h[3] >> 4) as u64 * 16);
                    let fb = if fr != 0 && (off >= h[1] as u32 || !first) { r[fr].wrapping_sub(fo) } else { r[4] };
                    let mut i = 0;
                    while i < n { let (co, op, inf) = (u[4 + i * 2] as u32, u[5 + i * 2] & 15, (u[5 + i * 2] >> 4) as usize); let w = |k: usize| u16a(&u, 4 + (i + k) * 2) as u64;
                        let sz = match op { 0 | 2 | 3 | 10 | 6 => 1, 1 => if inf == 0 { 2 } else { 3 }, 4 | 8 | 7 => 2, _ => 3 };
                        if co <= off { match op {
                            0 => { r[inf] = s.q(r[4]).unwrap_or(0); r[4] = r[4].wrapping_add(8); }
                            1 => r[4] = r[4].wrapping_add(if inf == 0 { w(1) * 8 } else { w(1) | w(2) << 16 }),
                            2 => r[4] = r[4].wrapping_add(inf as u64 * 8 + 8), 3 => r[4] = r[fr].wrapping_sub(fo),
                            4 => r[inf] = s.q(fb.wrapping_add(w(1) * 8)).unwrap_or(0), 5 => r[inf] = s.q(fb.wrapping_add(w(1) | w(2) << 16)).unwrap_or(0),
                            10 => { let k = inf as u64 * 8; let x = r[4]; done = s.q(x + k); r[4] = s.q(x + k + 24).unwrap_or(0); break 'chain; } _ => {} } }
                        i += sz; }
                    if (h[0] >> 3) & 4 != 0 { let o = 4 + ((n + 1) & !1) * 2; f = (u32a(&u, o), u32a(&u, o + 4), u32a(&u, o + 8)); first = false; } else { break; }
                } } }
        let mut nip = match done { Some(x) => x, None => { let x = s.q(r[4]).unwrap_or(0); r[4] = r[4].wrapping_add(8); x } };
        if nip == 0 { break; }
        // Hand-made code (hook stubs) has no unwind table: look for the next plausible return address instead.
        if module_at(ms, nip).map_or(true, |i| func_at(&ms[i], nip - 1).is_none()) {
            *exact = false; let mut ok = false;
            for _ in 0..512 { let Some(x) = s.q(r[4]) else { break }; r[4] += 8;
                if x > 0x10000 { if let Some(i) = module_at(ms, x) { if func_at(&ms[i], x - 1).is_some() { if let Some(c) = p.cached(x - 7, 7) {
                    if c[2] == 0xE8 || (c[5] == 0xFF && c[6] & 0x38 == 0x10) || (c[4] == 0xFF && c[5] & 0x38 == 0x10) || (c[1] == 0xFF && c[2] & 0x38 == 0x10) || (c[3] == 0xFF && c[4] & 0x38 == 0x10) || (c[0] == 0xFF && c[1] & 0x38 == 0x10) { nip = x; ok = true; break; } } } } } }
            if !ok { break; } }
        ip = nip; }
    out }

// Names of Windows' own functions, to tell waiting from working (system DLLs sit at the same address in every program).
fn exports(dll: &str) -> Vec<(u64, String)> { unsafe {
    let n = format!("{dll}\0"); let mut b = GetModuleHandleA(n.as_ptr()); if b.is_null() { b = LoadLibraryA(n.as_ptr()); } if b.is_null() { return vec![]; }
    let rd = |o: u32| (b.add(o as usize) as *const u32).read_unaligned(); let pe = rd(0x3C); let e = rd(pe + 24 + 112); let mut v = vec![];
    for i in 0..rd(e + 24) { let nm = std::ffi::CStr::from_ptr(b.add(rd(rd(e + 32) + i * 4) as usize) as *const i8).to_string_lossy().into_owned();
        let o = (b.add((rd(e + 36) + i * 2) as usize) as *const u16).read_unaligned() as u32; v.push((b as u64 + rd(rd(e + 28) + o * 4) as u64, nm)); }
    v.sort(); v } }

// VISE times every plugin's tick itself, with the wall clock. That also catches a mod whose call into the game is parked until
// other game work is done: it is on no thread then, so sampling can't see it. The table (VISE 0.9.10) is found by its shape:
// 568 bytes a plugin: used, name[64], length, count at 68, next at 72, 120 tick times in microseconds from 88.
struct Clock { at: Vec<(u64, String)>, seen: HashMap<String, (u32, Vec<u32>)> }
fn slot(p: &Proc, a: u64) -> Option<(String, u32, u32, Vec<u32>)> { let b = p.read(a, 568)?; let n = b[65] as usize; let (c, h) = (u32a(&b, 68), u32a(&b, 72));
    if b[0] != 1 || n == 0 || n > 63 || b[1 + n] != 0 || c > 120 || h > 120 { return None; } let nm = std::str::from_utf8(&b[1..1 + n]).ok()?; if nm.chars().any(|c| c.is_control()) { return None; }
    Some((nm.to_string(), c, h % 120, (0..120).map(|i| u32a(&b, 88 + i * 4)).collect())) }
fn clock(p: &Proc) -> Clock { let mut rg = vec![]; let mut a = 0u64; let mut m: MBI = unsafe { std::mem::zeroed() };
    while unsafe { VirtualQueryEx(p.h, a, &mut m, std::mem::size_of::<MBI>()) } != 0 { if m.state == 0x1000 && m.prot & 0xFF == 4 && m.kind != 0x40000 && m.size <= 64 << 20 { rg.push((m.size, m.base)); } let n = m.base + m.size; if n <= a { break; } a = n; }
    rg.sort_unstable(); let t = Instant::now(); let mut c = Clock { at: vec![], seen: HashMap::new() };
    for (s, b) in rg { if t.elapsed().as_secs() > 15 { break; } let Some(d) = p.read(b, s as usize) else { continue };
        for key in [&b"\x01vise-menu\0"[..], &b"\x01vise-luau\0"[..]] { for i in d.windows(key.len()).enumerate().filter(|w| w.1 == key).map(|w| w.0) {
            let mut f = b + i as u64; if slot(p, f).is_none() { continue; } while slot(p, f - 568).is_some() { f -= 568; }
            while let Some(x) = slot(p, f) { c.at.push((f, x.0)); f += 568; } if c.at.len() > 1 { return c; } c.at.clear(); } } } c }
impl Clock { fn poll(&mut self, p: &Proc) { for (a, n) in &self.at { if let Some((nm, _, h, v)) = slot(p, *a) { if nm != *n { continue; } let e = self.seen.entry(nm).or_insert((h, vec![])); let mut i = e.0; while i != h { e.1.push(v[i as usize]); i = (i + 1) % 120; } e.0 = h; } } }
    fn skip(&mut self, p: &Proc) { for (a, n) in &self.at { if let Some((nm, _, h, _)) = slot(p, *a) { if nm == *n { self.seen.entry(nm).or_insert((h, vec![])).0 = h; } } } } }

// ViceHook runs its mods' scripts one after another inside the first PLAYER_PED_ID call of a frame, so VISE's clock bills them all to
// whichever VISE mod makes that call. ViceHook notes whose script is running (time it was switched to, then its module): watching
// that note gives each mod its own time. The note is found by the code that writes it (ViceHook 0.33.0 and 0.34.0).
fn hook_note(p: &Proc, ms: &[Module]) -> Option<u64> { let m = ms.iter().find(|m| m.name.eq_ignore_ascii_case("ViceHook.dll"))?; let hd = p.read(m.base, 4096)?; let pe = u32a(&hd, 0x3C) as usize; let o = pe + 24 + u16a(&hd, pe + 20) as usize;
    let (sz, va) = (u32a(&hd, o + 8), u32a(&hd, o + 12)); let c = p.read(m.base + va as u64, sz as usize)?; let at = |i: usize| m.base + va as u64 + i as u64 + 7;
    let i = c.windows(23).position(|w| w[..6] == [0x48, 0x8B, 0x03, 0x48, 0x87, 0x05] && w[10..12] == [0xFF, 0x15] && w[16..19] == [0x48, 0x87, 0x05])?;
    let md = (at(i + 3) as i64 + u32a(&c, i + 6) as i32 as i64) as u64; let si = (at(i + 16) as i64 + u32a(&c, i + 19) as i32 as i64) as u64; if md == si + 8 { Some(si) } else { None } }
#[derive(Default)] struct Hooked { ms: HashMap<u64, (f64, f64)>, ticks: u64 }
static WATCH: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0); // 0 pause, 1 watch, 2 stop, 3 only see whether scripts run
static SCRIPTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); // goes up while ViceHook's scripts run
fn watch(h: usize, a: u64) -> Hooked { use std::sync::atomic::Ordering::Relaxed; let mut r = Hooked::default(); let mut cur = 0u64; let mut st = Instant::now(); let mut last = Instant::now();
    loop { let look = match WATCH.load(Relaxed) { 2 => return r, 0 => { cur = 0; std::thread::sleep(Duration::from_millis(5)); continue; } w => w == 3 };
        let mut b = [0u64; 2]; let mut n = 0; if unsafe { ReadProcessMemory(h as H, a, b.as_mut_ptr() as *mut u8, 16, &mut n) } == 0 { return r; }
        let now = Instant::now(); let m = if b[0] != 0 { b[1] } else { 0 };
        if m != 0 && m != cur { SCRIPTS.fetch_add(1, Relaxed); } if look { cur = 0; last = now; std::thread::sleep(Duration::from_micros(200)); continue; }
        if m != cur { if cur != 0 { let d = (now - st).as_secs_f64() * 1000.0; let e = r.ms.entry(cur).or_default(); e.0 += d; if d > e.1 { e.1 = d; } last = now; } else if (now - last).as_millis() >= 8 { r.ticks += 1; } cur = m; st = now; }
        while now.elapsed().as_micros() < 15 { std::hint::spin_loop(); } } }

// Menus, loading screens and the pause menu cost different things than playing, so they aren't measured. They are told by the game's
// script steps: those only run in the story. VISE's table shows them, or else ViceHook's note; with neither, everything counts.
// Right after the story first loads the mods still set themselves up, so 20 s more are left out then, and 2 s after any other stop.
// A later load looks the same as a long look at the map from here. The map is far more common, so both get the 2 s.
struct Story { last: u64, call: Instant, still: f64, seen: bool, idle: bool, from: Instant, next: Instant, known: bool, first: bool }
impl Story { fn new(known: bool, ran: bool) -> Self { let n = Instant::now(); Story { last: u64::MAX, call: n, still: 0.0, seen: false, idle: false, from: n, next: n, known, first: !ran } }
    fn on(&mut self, p: &Proc, vc: &Clock) -> bool { if !self.known { return true; } let now = Instant::now();
        if now >= self.next { self.next = now + Duration::from_millis(100);
            let s = if vc.at.is_empty() { SCRIPTS.load(std::sync::atomic::Ordering::Relaxed) } else { vc.at.iter().filter_map(|(a, _)| p.read(a + 72, 4)).map(|b| u32a(&b, 0) as u64).fold(7u64, |h, x| h.wrapping_mul(131).wrapping_add(x)) };
            self.step(now, s); }
        self.plays(now) }
    fn plays(&self, now: Instant) -> bool { self.seen && !self.idle && now >= self.from }
    // This isn't called while another window is in front, so a long time between two calls counts as 0.25 s at most.
    fn step(&mut self, now: Instant, s: u64) { let dt = (now - self.call).as_secs_f64().min(0.25); self.call = now;
        if self.last == u64::MAX { self.last = s; }
        else if s != self.last { self.last = s; if self.idle { self.from = now + Duration::from_secs(if self.first { 20 } else { 2 }); } self.idle = false; self.first = false; self.seen = true; self.still = 0.0; }
        else { self.still += dt; if self.still > 1.0 { self.idle = true; } } } }

#[cfg(test)] mod tests { use super::*;
    // Plays a list of (seconds, game in front, story running) and gives the seconds that would be measured.
    fn run(ran: bool, plan: &[(f64, bool, bool)]) -> f64 { let mut s = Story::new(true, ran); let mut now = s.call; let (mut n, mut got) = (0u64, 0.0);
        for &(secs, front, runs) in plan { for _ in 0..(secs * 10.0) as u32 { now += Duration::from_millis(100); if runs { n += 1; } if front { s.step(now, n); if s.plays(now) { got += 0.1; } } } } got }
    #[test] fn already_playing() { let x = run(true, &[(30.0, true, true)]); assert!(x > 29.0, "{x}"); }
    #[test] fn start_from_a_paused_game() { let x = run(true, &[(10.0, false, false), (3.0, true, false), (30.0, true, true)]); assert!(x > 27.0 && x < 29.0, "{x}"); }
    #[test] fn looking_at_the_bar_all_the_time() { let x = run(true, &[(20.0, false, false), (2.0, true, false), (15.0, true, true), (20.0, false, false), (2.0, true, false), (15.0, true, true), (40.0, false, false), (2.0, true, false), (15.0, true, true)]); assert!(x > 36.0 && x < 41.0, "{x}"); }
    #[test] fn first_load_is_left_out() { let x = run(false, &[(30.0, true, false), (30.0, true, true)]); assert!(x > 9.0 && x < 11.0, "{x}"); }
    #[test] fn two_minutes_in_the_map() { let x = run(true, &[(5.0, false, false), (120.0, true, false), (30.0, true, true)]); assert!(x > 27.0 && x < 29.0, "{x}"); }
    #[test] fn the_map_halfway() { let x = run(true, &[(10.0, true, true), (60.0, true, false), (30.0, true, true)]); assert!(x > 37.0 && x < 40.0, "{x}"); }
    #[test] fn a_menu_never_counts() { let x = run(true, &[(40.0, true, false)]); assert!(x == 0.0, "{x}"); }
}

// For the window (the "gui" argument): it says what is going on, as lines that start with @, and stops when asked. The window must not
// just end this program: that could happen while one of the game's threads is paused, and that thread would then never go on.
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn stopped() -> bool { STOP.load(std::sync::atomic::Ordering::Relaxed) }
fn listen() { std::thread::spawn(|| { let mut l = String::new(); while matches!(std::io::stdin().read_line(&mut l), Ok(n) if n > 0) && l.trim() != "stop" { l.clear(); } STOP.store(true, std::sync::atomic::Ordering::Relaxed); }); }
struct Tell { on: bool, last: &'static str, at: Instant }
impl Tell { fn say(&mut self, what: &'static str, span: f64, secs: f64) { if !self.on || (what == self.last && self.at.elapsed().as_millis() < 250) { return; } self.last = what; self.at = Instant::now(); println!("@{what} {span:.1} {secs:.0}"); let _ = std::io::stdout().flush(); } }

// How long the game has been running, in seconds.
fn age(h: H) -> f64 { unsafe { let (mut c, mut e, mut k, mut u, mut n) = (0, 0, 0, 0, 0); if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) == 0 { return 1e9; } GetSystemTimeAsFileTime(&mut n); n.saturating_sub(c) as f64 / 1e7 } }
// The game loads its mods some seconds after it starts, and VISE sets up its mods later still. Looking only once, right at the
// start, found none of them: so look until their number has stayed the same for 10 s, or the game has been running for 2 minutes.
fn loaded(p: &Proc, exe: &str) -> Option<(Vec<Module>, Clock)> { let mut last = usize::MAX; let mut since = Instant::now(); let mut said = false;
    loop { let ms = modules(p, exe); let n = ms.iter().filter(|m| m.kind == Kind::Mod || m.kind == Kind::Loader).count(); if n != last { last = n; since = Instant::now(); }
        let old = age(p.h) > 120.0;
        if old || (n > 0 && since.elapsed().as_secs() >= 10) { let c = clock(p); if old || !c.at.is_empty() || !ms.iter().any(|m| m.name.eq_ignore_ascii_case("vise_core.dll")) { return Some((ms, c)); } }
        if !said { said = true; println!("The game has just started. Waiting for its mods to load..."); let _ = std::io::stdout().flush(); }
        for _ in 0..10 { if stopped() || unsafe { WaitForSingleObject(p.h, 200) } == 0 { return None; } } } }

// Suspect-Native starts a new log for each session, so "log=" may also name their folder: then it's the newest log of the game itself
// (the launcher's own log and the lists of pipelines are next to it).
fn session_log(l: String) -> String { if !std::path::Path::new(&l).is_dir() { return l; }
    std::fs::read_dir(&l).ok().and_then(|d| d.flatten().filter(|e| { let n = e.file_name().to_string_lossy().to_lowercase(); n.strip_prefix("suspect-native-play-").map_or(false, |r| r.contains("-native")) && !n.contains("pipelines") && n.ends_with(".log") })
        .filter_map(|e| Some((e.metadata().ok()?.created().ok()?, e.path()))).max()).map_or(l, |x| x.1.to_string_lossy().into_owned()) }

#[derive(Default, Clone)] struct Cost { work: u64, wait: u64, bg: u64, doing: HashMap<String, u64> }
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let secs: f64 = args.iter().find_map(|a| a.parse().ok()).unwrap_or(30.0);
    let exe = args.iter().find_map(|a| a.strip_prefix("exe=")).unwrap_or("suspect-native.exe").to_string();
    let log = args.iter().find_map(|a| a.strip_prefix("log=")).map(String::from);
    let out = args.iter().find_map(|a| a.strip_prefix("out=")).map(String::from);
    let gui = args.iter().any(|a| a == "gui"); if gui { listen(); } let mut tell = Tell { on: gui, last: "", at: Instant::now() };
    let mut pid = find_pid(&exe); if pid.is_none() { println!("Waiting for the game ({exe}) to start..."); while pid.is_none() { tell.say("nogame", 0.0, secs); std::thread::sleep(Duration::from_secs(1)); if stopped() { println!("Stopped."); return; } pid = find_pid(&exe); } }
    tell.say("mods", 0.0, secs);
    let pid = pid.unwrap(); let h = unsafe { OpenProcess(0x100410, 0, pid) }; if h.is_null() { println!("Can't open the game."); std::process::exit(1); }
    unsafe { timeBeginPeriod(1); SetThreadPriority(GetCurrentThread(), 15); } let any = args.iter().any(|a| a == "anywindow"); let limit: f64 = args.iter().find_map(|a| a.strip_prefix("giveup=")).and_then(|x| x.parse().ok()).unwrap_or(600.0);
    let mut p = Proc { h, pages: HashMap::new() }; let Some((ms, mut vc)) = loaded(&p, &exe) else { println!("{}", if stopped() { "Stopped." } else { "The game closed." }); return; }; let mods = ms.iter().filter(|m| m.kind == Kind::Mod || m.kind == Kind::Loader).count();
    println!("Found the game (pid {pid}) with {mods} mod files loaded. I need {secs:.0} seconds of normal play: only time in the story with the game in front counts, not menus or loading."); let _ = std::io::stdout().flush();
    let mut ex: Vec<(u64, String)> = vec![]; for d in ["ntdll.dll", "win32u.dll", "kernelbase.dll", "kernel32.dll", "user32.dll", "dxgi.dll", "d3d12.dll", "d3d11.dll", "xinput1_4.dll", "hid.dll", "ws2_32.dll", "ucrtbase.dll", "msvcrt.dll", "vcruntime140.dll", "winmm.dll", "gdi32.dll"] { ex.extend(exports(d)); } ex.sort();
    let sysname = |a: u64| { let i = ex.partition_point(|e| e.0 <= a); if i > 0 && a - ex[i - 1].0 < 0x3000 { ex[i - 1].1.clone() } else { String::new() } };
    let log = log.map(session_log); let mut log_at = log.as_ref().and_then(|l| std::fs::metadata(l).ok()).map_or(0, |m| m.len()); let mut fps: Vec<f64> = vec![]; let mut front = Instant::now(); let mut log_next = Instant::now(); let mut ticks = 0u64; use std::sync::atomic::Ordering::Relaxed; let note = hook_note(&p, &ms); let hk = note.map(|a| { let h = h as usize; std::thread::spawn(move || watch(h, a)) }); let mut vnext = Instant::now(); let mut was_away = true; let mut away = 0.0; let mut story = Story::new(!vc.at.is_empty() || note.is_some(), age(h) > 120.0 && vc.at.iter().any(|(a, _)| slot(&p, *a).map_or(false, |x| x.1 == 120))); let mut menus = 0.0f64;

    let mut th: HashMap<u32, (H, u64, String)> = HashMap::new(); let mut busy: Vec<u32> = vec![]; let mut costs: BTreeMap<String, Cost> = BTreeMap::new(); let mut bases: HashMap<String, Kind> = HashMap::new();
    let (mut rounds, mut samples, mut approx, mut held) = (0u64, 0u64, 0u64, 0f64); let mut maxheld = 0f64; let mut by_thread: HashMap<String, (u64, u64)> = HashMap::new(); let mut used: HashMap<u32, (u64, u64, f64)> = HashMap::new(); let mut patched: HashMap<u64, bool> = HashMap::new();
    let start = Instant::now(); let mut refresh = Instant::now() - Duration::from_secs(9); let mut span = 0.0f64; let mut warm = true;
    while span < secs && start.elapsed().as_secs_f64() < limit && !stopped() {
        if !any && !in_front(pid) { tell.say("away", span, secs); std::thread::sleep(Duration::from_millis(100)); away += 0.1; front = Instant::now(); was_away = true; WATCH.store(0, Relaxed); continue; }
        if !story.on(&p, &vc) { tell.say(if story.seen && !story.idle { "soon" } else { "menu" }, span, secs); WATCH.store(3, Relaxed); if unsafe { WaitForSingleObject(h, 20) } == 0 { println!("The game closed."); break; } menus += 0.02; front = Instant::now(); was_away = true; continue; }
        WATCH.store(1, Relaxed); tell.say("measure", span, secs);
        if was_away { vc.skip(&p); was_away = false; vnext = Instant::now(); } else if vnext.elapsed().as_secs_f64() > 0.7 { vc.poll(&p); vnext = Instant::now(); }
        if unsafe { WaitForSingleObject(h, 0) } == 0 { println!("The game closed."); break; }
        if refresh.elapsed().as_secs_f64() > if warm { 1.0 } else { 4.0 } {
            let mut use_: Vec<(u64, u32)> = vec![];
            for t in thread_ids(pid) { let e = th.entry(t).or_insert_with(|| unsafe { let o = OpenThread(0x4A | 0x800, 0, t); let mut d = std::ptr::null_mut(); let mut nm = String::new();
                    if !o.is_null() && GetThreadDescription(o, &mut d) >= 0 && !d.is_null() { let mut n = 0; while *d.add(n) != 0 { n += 1; } nm = String::from_utf16_lossy(std::slice::from_raw_parts(d, n)); LocalFree(d as H); }
                    (o, 0, if nm.is_empty() { format!("thread {t}") } else { nm }) });
                let mut c = 0; if e.0.is_null() || unsafe { QueryThreadCycleTime(e.0, &mut c) } == 0 { continue; } if e.1 != 0 { use_.push((c - e.1, t)); } e.1 = c; }
            use_.sort_unstable_by(|a, b| b.cmp(a)); let floor = 0u64;
            if !use_.is_empty() { busy = use_.iter().filter(|x| x.0 > floor).take(400).map(|x| x.1).collect(); warm = false; }
            refresh = Instant::now(); }
        if log_next.elapsed().as_secs_f64() > 1.0 { log_next = Instant::now(); if let Some(l) = &log { if let Ok(mut f) = std::fs::File::open(l) { let _ = f.seek(SeekFrom::Start(log_at)); let mut b = vec![]; let _ = f.read_to_end(&mut b);
            if let Some(e) = b.iter().rposition(|&c| c == b'\n') { log_at += e as u64 + 1; if front.elapsed().as_secs_f64() > 6.0 { for l in String::from_utf8_lossy(&b[..e]).lines() { if let Some(i) = l.find(" fps, ") { if l.contains("ms/frame") { if let Some(x) = l[..i].rsplit(' ').next().and_then(|x| x.parse::<f64>().ok()) { if x > 0.0 { fps.push(x); } } } } } } } } } }
        if busy.is_empty() { std::thread::sleep(Duration::from_millis(20)); continue; }
        let r0 = Instant::now(); rounds += 1;
        for &t in &busy { let (th_h, _, tname) = &th[&t]; let mut cy = 0; unsafe { QueryThreadCycleTime(*th_h, &mut cy); } let tsc = unsafe { std::arch::x86_64::_rdtsc() };
            /* cycles, time, share left over */ let e = used.entry(t).or_insert((cy, tsc, 0.0)); let share = (cy.saturating_sub(e.0) as f64 / tsc.saturating_sub(e.1).max(1) as f64).min(1.0); e.0 = cy; e.1 = tsc; let mut c = Ctx { b: [0; 1232] }; c.b[0x30..0x34].copy_from_slice(&0x100003u32.to_le_bytes());
            let mut st = Stack { lo: 0, b: vec![0u8; 0x10000] }; let mut n = 0usize;
            let s0 = Instant::now();
            unsafe { if SuspendThread(*th_h) == u32::MAX { continue; }
                let ok = GetThreadContext(*th_h, &mut c) != 0;
                if ok { st.lo = u64::from_le_bytes(c.b[0x98..0xA0].try_into().unwrap()); let mut want = 0x10000usize;
                    let mut m: MBI = std::mem::zeroed(); if VirtualQueryEx(h, st.lo, &mut m, std::mem::size_of::<MBI>()) != 0 { want = want.min((m.base + m.size - st.lo) as usize); }
                    ReadProcessMemory(h, st.lo, st.b.as_mut_ptr(), want, &mut n); }
                ResumeThread(*th_h); if !ok || n == 0 { continue; } }
            let el = s0.elapsed().as_secs_f64(); held += el; if el > maxheld { maxheld = el; }
            st.b.truncate(n); samples += 1;
            let mut r = [0u64; 16]; for i in 0..16 { r[i] = u64::from_le_bytes(c.b[0x78 + i * 8..0x80 + i * 8].try_into().unwrap()); }
            let ip = u64::from_le_bytes(c.b[0xF8..0x100].try_into().unwrap()); let mut exact = true; let fr = unwind(&mut p, &ms, ip, &mut r, &st, &mut exact);
            let leaf = sysname(ip); let wait = ["NtWait", "ZwWait", "NtDelayExecution", "ZwDelayExecution", "NtRemoveIoCompletion", "ZwRemoveIoCompletion", "NtSignalAndWait", "ZwSignalAndWait", "NtUserMsgWait", "NtUserGetMessage", "NtUserWaitMessage", "NtAlertThread", "NtYield", "ZwYield"].iter().any(|w| leaf.starts_with(w))
                // Reading from a device or pipe can be work or just waiting for data, and both look the same from here. So such a look counts
                // as work only as often as the thread really used the processor since the look before.
                || (leaf.len() > 2 && ["ReadFile", "WriteFile", "DeviceIoControlFile", "FsControlFile"].contains(&&leaf[2..]) && { let e = used.get_mut(&t).unwrap(); e.2 += share; if e.2 >= 1.0 { e.2 -= 1.0; false } else { true } });
            let bt = by_thread.entry(tname.clone()).or_default(); if wait { bt.1 += 1 } else { bt.0 += 1 }
            // The owner is the innermost mod in the call chain. A hook that is merely wrapped around the game's own function
            // isn't charged for that function: it can be told by the function's patched first bytes.
            if fr.iter().filter_map(|f| f.1).any(|m| ms[m].name.eq_ignore_ascii_case("vise_core.dll")) && fr.iter().filter_map(|f| f.1).any(|m| ms[m].kind == Kind::Mod) { ticks += 1; }
            let mut owner: Option<usize> = None; let mut loader: Option<usize> = None;
            for i in 0..fr.len() { let Some(m) = fr[i].1 else { continue }; let k = ms[m].kind; if k != Kind::Mod && k != Kind::Loader { continue; }
                if i > 0 { if let Some(cm) = fr[i - 1].1 { if ms[cm].kind != Kind::Mod && ms[cm].kind != Kind::Loader { if let Some(f) = func_at(&ms[cm], fr[i - 1].0.max(1) - if i > 1 { 1 } else { 0 }) { let a = ms[cm].base + f.0 as u64;
                    if *patched.entry(a).or_insert_with(|| p.cached(a, 8).map_or(false, |c| c[0] == 0xE9 || (c[0] == 0xFF && c[1] == 0x25) || (c[0] == 0x48 && c[1] == 0xFF && c[2] == 0x25))) { continue; } } } } }
                if k == Kind::Mod { owner = Some(i); break; } else if loader.is_none() { loader = Some(i); } }
            let Some(oi) = owner.or(loader) else { continue }; let om = fr[oi].1.unwrap(); if !exact { approx += 1; }
            let outer = fr.iter().rev().filter_map(|f| f.1).find(|&m| ms[m].kind != Kind::System); let bg = outer.map_or(false, |m| ms[m].kind == Kind::Mod || ms[m].kind == Kind::Loader)
                && fr.iter().rev().take(3).any(|f| f.1.map_or(false, |m| ms[m].kind == Kind::System) && ["BaseThreadInitThunk", "RtlUserThreadStart"].contains(&sysname(f.0).as_str())); // a mod's script on a fiber isn't a background thread
            let e = costs.entry(ms[om].name.clone()).or_default(); bases.insert(ms[om].name.clone(), ms[om].kind); 
            if bg { if !wait { e.bg += 1; } } else {
                if wait { e.wait += 1 } else { e.work += 1 }
                let what = if !leaf.is_empty() && fr[0].1.map_or(false, |m| ms[m].kind == Kind::System) { leaf } else { match fr[0].1 { Some(m) if m == om => "its own code".into(), Some(m) => format!("code in {}", ms[m].name), None => "generated code".into() } };
                *e.doing.entry(what).or_default() += 1; } }
        let el = r0.elapsed(); let step = Duration::from_micros(2500); if el < step { std::thread::sleep(step - el); }
        span += r0.elapsed().as_secs_f64(); }
    if gui && span < 1.0 { println!("Nothing was measured, so there is no report."); return; }

    if let Some(f) = args.iter().find_map(|a| a.strip_prefix("fps=")).and_then(|x| x.parse().ok()) { fps = vec![f]; }
    let f = if fps.is_empty() { 0.0 } else { fps.len() as f64 / fps.iter().map(|x| 1.0 / x).sum::<f64>() }; let frame = if f > 0.0 { 1000.0 / f } else { 0.0 };
    let per = |n: u64| if rounds == 0 { 0.0 } else { n as f64 / rounds as f64 * if frame > 0.0 { frame } else { 100.0 } }; let unit = if frame > 0.0 { "ms per frame" } else { "% of the time" };
    let mut hooked = 0.0f64; let mut o = String::new(); use std::fmt::Write as W;
    let _ = writeln!(o, "MOD PROFILER   {span:.0} s measured, {rounds} looks at {} busy threads", busy.len());
    if f > 0.0 { let _ = writeln!(o, "Frame rate: {f:.1} fps on average, {frame:.1} ms per real frame (lowest reading {:.1}, highest {:.1}; generated frames not counted)", fps.iter().cloned().fold(f64::MAX, f64::min), fps.iter().cloned().fold(0.0, f64::max)); } else { let _ = writeln!(o, "Frame rate: not found in the game's log, so costs are in % of the time"); }
    if mods == 0 { let _ = writeln!(o, "NOTE: no mods were found in the game, so this report says nothing about them. Start the game, play for a moment, and measure again."); }
    if ms.iter().any(|m| m.name.eq_ignore_ascii_case("vise_core.dll")) && (ticks as f64) < rounds as f64 * 0.01 { let _ = writeln!(o, "NOTE: VISE's mods were hardly running. Was the game paused or in a menu? Measure again while you play."); }
    if away > 1.0 { let _ = writeln!(o, "Skipped {away:.0} s with another window in front."); }
    if menus > 2.0 { let _ = writeln!(o, "Skipped {menus:.0} s of menus and loading, with the first seconds after them."); }
    if span < secs * 0.5 { let _ = writeln!(o, "NOTE: only {span:.0} of {secs:.0} seconds were measured, so don't rely on this report. Measure again while you play."); }
    WATCH.store(2, Relaxed);
    if let Some(r) = hk.and_then(|t| t.join().ok()) { if r.ticks > 0 { let mut v: Vec<_> = r.ms.iter().map(|(m, x)| (x.0 / r.ticks as f64, x.1, module_at(&ms, *m).map_or("?", |i| ms[i].name.as_str()))).collect(); v.sort_by(|a, b| b.0.total_cmp(&a.0));
        let _ = writeln!(o, "\nVICEHOOK MODS: time each one's script takes ({} frames)\n{:<28}{:>9}{:>10}", r.ticks, "mod", "ms/frame", "longest"); for (a, m, n) in &v { let _ = writeln!(o, "{n:<28}{a:>9.2}{m:>10.1}"); } let _ = writeln!(o, "{:<28}{:>9.2}", "all together", v.iter().map(|x| x.0).sum::<f64>()); hooked = v.iter().map(|x| x.0).sum(); } }
    else if ms.iter().any(|m| m.name.eq_ignore_ascii_case("ViceHook.dll")) { let _ = writeln!(o, "\nNOTE: this ViceHook version isn't one I can read script times from. The first VISE mod below may be billed for ViceHook's mods: don't blame it on this report."); }
    if vc.at.is_empty() && ms.iter().any(|m| m.name.eq_ignore_ascii_case("vise_core.dll")) { let _ = writeln!(o, "\nNOTE: VISE's own clock couldn't be read (this version may keep it differently), so there is no table of VISE mods. The sampled costs below still count."); }
    let mut v: Vec<_> = vc.seen.iter().filter(|x| !x.1 .1.is_empty()).map(|(n, x)| { let q = &x.1; (q.iter().map(|&a| a as f64).sum::<f64>() / q.len() as f64 / 1000.0, *q.iter().max().unwrap() as f64 / 1000.0, q.iter().filter(|&&a| a > 8000).count() as f64 * 100.0 / q.len() as f64, n, q.len()) }).collect(); v.sort_by(|a, b| b.0.total_cmp(&a.0));
    if !v.is_empty() { let _ = writeln!(o, "\nHOW LONG EACH VISE MOD HOLDS UP THE GAME'S SCRIPT STEP, by VISE's own clock ({} steps)\n{:<28}{:>9}{:>10}{:>18}", v[0].4, "mod", "ms/step", "longest", "steps over 8 ms"); for (a, m, h, n, _) in v.iter().filter(|x| x.0 >= 0.005) { let _ = writeln!(o, "{n:<28}{a:>9.2}{m:>10.1}{h:>17.0}%"); }
        if hooked >= 1.0 { let _ = writeln!(o, "The first mod to ask for the player each frame (most likely {}) is also billed for all ViceHook mods above: take {hooked:.1} ms off it.", v[0].3); } }
    let _ = writeln!(o, "\nCOST ON THE GAME'S OWN THREADS, {unit}   (working = using the processor, waiting = making the game stand still)\n{:<28}{:>9}{:>9}{:>9}   {}", "mod", "total", "working", "waiting", "mostly");
    let mut rows: Vec<_> = costs.iter().collect(); rows.sort_by_key(|(_, c)| std::cmp::Reverse(c.work + c.wait));
    let top = |m: &HashMap<String, u64>, n: usize| { let mut v: Vec<_> = m.iter().collect(); let t: u64 = m.values().sum(); v.sort_by(|a, b| b.1.cmp(a.1)); v.iter().take(n).map(|(k, c)| format!("{k} {:.0}%", **c as f64 * 100.0 / t.max(1) as f64)).collect::<Vec<_>>().join(", ") };
    for (n, c) in rows.iter().filter(|(_, c)| c.work + c.wait > 0) { let tag = if bases[*n] == Kind::Loader { format!("{n} (loader)") } else { n.to_string() };
        let _ = writeln!(o, "{tag:<28}{:>9.2}{:>9.2}{:>9.2}   {}", per(c.work + c.wait), per(c.work), per(c.wait), top(&c.doing, 3)); }
    let mut bg: Vec<_> = costs.iter().filter(|(_, c)| c.bg > 0).collect(); bg.sort_by_key(|(_, c)| std::cmp::Reverse(c.bg));
    if !bg.is_empty() { let _ = writeln!(o, "\nMODS' OWN BACKGROUND THREADS, % of one processor core   (rarely slows the game directly)"); for (n, c) in bg.iter().take(12) { let _ = writeln!(o, "{n:<28}{:>9.1}", c.bg as f64 * 100.0 / rounds.max(1) as f64); } }
    let mut t: Vec<_> = by_thread.iter().collect(); t.sort_by_key(|x| std::cmp::Reverse(x.1 .0)); let _ = writeln!(o, "\nBUSIEST THREADS, % of the time working"); for (n, c) in t.iter().take(8) { let _ = writeln!(o, "{n:<40}{:>6.0}", c.0 as f64 * 100.0 / rounds.max(1) as f64); }
    let quiet: Vec<_> = ms.iter().filter(|m| m.kind == Kind::Mod && !costs.contains_key(&m.name)).map(|m| m.name.as_str()).collect();
    let _ = writeln!(o, "\nNot seen doing anything: {}", if quiet.is_empty() { "-".into() } else { quiet.join(", ") });
    let _ = writeln!(o, "Checks: each look paused a thread {:.0} us on average (longest {:.1} ms); {:.1}% of the mod samples have an estimated call chain.", held * 1e6 / samples.max(1) as f64, maxheld * 1000.0, approx as f64 * 100.0 / costs.values().map(|c| c.work + c.wait + c.bg).sum::<u64>().max(1) as f64);
    print!("\n{o}"); if let Some(x) = out { match std::fs::write(&x, &o) { Ok(_) => println!("\nSaved to {x}"), Err(e) => println!("\nCouldn't save the report: {e}") } }
}
