//! Лічильник кадрів. Windows сама повідомляє про кожен показаний кадр (ETW), тож у гру ми не втручаємося
//! і захист від читерства цього не бачить. Номери подій звірено з відкритою програмою Intel PresentMon.
use super::*;
use crate::panel::Frames;
use std::collections::{HashMap, VecDeque};
use windows_sys::core::GUID;
use windows_sys::Win32::System::Diagnostics::Etw::*;
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

const DXGI: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
const D3D9: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);
const KERNEL: GUID = GUID::from_u128(0x802EC45A_1E99_4B83_9920_87C98277BA9D);
const NAME: &str = "GoPadFrames";
/// Проміжок для «1 % найповільніших», у сотнях наносекунд.
const KEEP: i64 = 10 * SECOND;
const SECOND: i64 = 10_000_000;

/// Процес, чи подія від ядра, вікно виводу. Події ядра – запасні: для Vulkan і OpenGL.
type Source = (u32, bool, u64);
static SEEN: Mutex<Option<HashMap<Source, VecDeque<i64>>>> = Mutex::new(None);
static SESSION: Mutex<Option<u64>> = Mutex::new(None);

#[repr(C)]
struct Properties { p: EVENT_TRACE_PROPERTIES, name: [u16; 32] }

fn properties() -> Properties {
    let mut p: Properties = unsafe { std::mem::zeroed() };
    p.p.Wnode.BufferSize = size_of::<Properties>() as u32;
    p.p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.p.Wnode.ClientContext = 1;
    p.p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.p.BufferSize = 64;
    p.p.FlushTimer = 1;
    p.p.LoggerNameOffset = std::mem::offset_of!(Properties, name) as u32;
    p
}

unsafe fn stop_session() {
    let none: CONTROLTRACE_HANDLE = std::mem::zeroed();
    ControlTraceW(none, wide(NAME).as_ptr(), &mut properties().p, EVENT_TRACE_CONTROL_STOP);
}

#[repr(C)]
struct Only { filter_in: u8, reserved: u8, count: u16, ids: [u16; 2] }

pub fn start() {
    let mut session = SESSION.lock().unwrap();
    if session.is_some() || !is_admin() { return; }
    unsafe {
        stop_session(); // могла лишитися після аварійного завершення
        let mut h: CONTROLTRACE_HANDLE = std::mem::zeroed();
        if StartTraceW(&mut h, wide(NAME).as_ptr(), &mut properties().p) != 0 { return; }
        for (guid, keyword, ids) in [(DXGI, 0x2, [42, 55]), (D3D9, 0x2, [1, 1]), (KERNEL, 0x800_0000, [184, 184])] {
            let count = if ids[0] == ids[1] { 1 } else { 2 };
            let only = Only { filter_in: 1, reserved: 0, count, ids };
            let mut filter: EVENT_FILTER_DESCRIPTOR = std::mem::zeroed();
            filter.Ptr = &only as *const _ as u64;
            filter.Size = 4 + 2 * count as u32;
            filter.Type = EVENT_FILTER_TYPE_EVENT_ID;
            let mut p: ENABLE_TRACE_PARAMETERS = std::mem::zeroed();
            p.Version = ENABLE_TRACE_PARAMETERS_VERSION_2;
            p.EnableFilterDesc = &mut filter;
            p.FilterDescCount = 1;
            EnableTraceEx2(h, &guid, EVENT_CONTROL_CODE_ENABLE_PROVIDER, TRACE_LEVEL_INFORMATION as u8, keyword, 0, 0, &p);
        }
        let mut name = wide(NAME);
        let mut log: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
        log.LoggerName = name.as_mut_ptr();
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        let t = OpenTraceW(&mut log);
        let id: u64 = std::mem::transmute(t);
        if id == u64::MAX { return stop_session(); }
        *SEEN.lock().unwrap() = Some(HashMap::new());
        *session = Some(id);
        // Потік завершиться сам, коли зупинимо сеанс.
        std::thread::spawn(move || {
            let t: PROCESSTRACE_HANDLE = std::mem::transmute(id);
            ProcessTrace(&t, 1, std::ptr::null(), std::ptr::null());
            CloseTrace(t);
        });
    }
}

pub fn stop() {
    if SESSION.lock().unwrap().take().is_none() { return; }
    unsafe { stop_session() };
    *SEEN.lock().unwrap() = None;
}

unsafe extern "system" fn on_event(e: *mut EVENT_RECORD) {
    let e = &*e;
    let h = &e.EventHeader;
    let g = h.ProviderId;
    let kernel = g.data1 == KERNEL.data1;
    if ![DXGI.data1, D3D9.data1, KERNEL.data1].contains(&g.data1) { return; }
    let mut chain = 0;
    if !kernel {
        // Спершу вказівник на вікно виводу, за ним прапорці.
        let p = if h.Flags & EVENT_HEADER_FLAG_32_BIT_HEADER as u16 != 0 { 4 } else { 8 };
        if (e.UserDataLength as usize) < p + 4 || e.UserData.is_null() { return; }
        let data = std::slice::from_raw_parts(e.UserData as *const u8, p + 4);
        let flags = u32::from_le_bytes(data[p..].try_into().unwrap());
        // DXGI_PRESENT_TEST: гра лише питає, чи видно її вікно.
        if g.data1 == DXGI.data1 && flags & 1 != 0 { return; }
        chain = data[..p].iter().rev().fold(0, |v, b| v << 8 | *b as u64);
    }
    if let Some(all) = SEEN.lock().unwrap().as_mut() { add(all, (h.ProcessId, kernel, chain), h.TimeStamp); }
}

fn add(all: &mut HashMap<Source, VecDeque<i64>>, from: Source, at: i64) {
    let q = all.entry(from).or_default();
    q.push_back(at);
    while q.front().is_some_and(|f| at - f > KEEP) || q.len() > 5000 { q.pop_front(); }
    // Давно закриті програми.
    if all.len() > 64 { all.retain(|_, q| q.back().is_some_and(|b| at - b < KEEP)); }
}

pub fn read() -> Option<Frames> {
    let (mut pid, mut t) = (0, unsafe { std::mem::zeroed::<FILETIME>() });
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        GetSystemTimeAsFileTime(&mut t);
    }
    let now = (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64;
    frames(SEEN.lock().unwrap().as_ref()?, pid, now)
}

fn frames(all: &HashMap<Source, VecDeque<i64>>, pid: u32, now: i64) -> Option<Frames> {
    let recent = |q: &VecDeque<i64>| {
        let last = q.back().copied().unwrap_or(0);
        // Windows віддає події пачками раз на секунду.
        if now - last > 3 * SECOND { return 0; }
        q.iter().rev().take_while(|t| last - **t <= SECOND).count()
    };
    let best = |kernel: bool| all.iter().filter(|(k, _)| k.0 == pid && k.1 == kernel)
        .map(|(_, q)| (recent(q), q)).filter(|(n, _)| *n >= 2).max_by_key(|(n, _)| *n);
    let (n, q) = best(false).or_else(|| best(true))?;
    let span = (q[q.len() - 1] - q[q.len() - n]).max(1) as f32 / SECOND as f32;
    let fps = (n - 1) as f32 / span;
    let mut times: Vec<i64> = q.iter().zip(q.iter().skip(1)).map(|(a, b)| b - a).collect();
    times.sort_by(|a, b| b.cmp(a));
    let worst = (times.len() / 100).max(1);
    let low = (times.len() >= 100).then(|| SECOND as f32 * worst as f32 / times[..worst].iter().sum::<i64>().max(1) as f32);
    Some(Frames { fps, ms: 1000.0 / fps, low })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(from: Source, step: i64, n: i64) -> HashMap<Source, VecDeque<i64>> {
        let mut all = HashMap::new();
        for i in 0..n { add(&mut all, from, i * step); }
        all
    }

    #[test]
    fn counts_frames_per_second() {
        let all = play((7, false, 1), SECOND / 60, 300);
        let now = SECOND * 5;
        let f = frames(&all, 7, now).unwrap();
        assert!((f.fps - 60.0).abs() < 0.1 && (f.low.unwrap() - 60.0).abs() < 0.1, "{f:?}");
        assert!(frames(&all, 8, now).is_none());
        assert!(frames(&all, 7, now + 9 * SECOND).is_none()); // гра стоїть
    }

    #[test]
    fn kernel_events_only_when_nothing_better() {
        let mut all = play((7, true, 0), SECOND / 120, 600);
        assert!((frames(&all, 7, SECOND * 5).unwrap().fps - 120.0).abs() < 0.5);
        for i in 0..300 { add(&mut all, (7, false, 5), i * SECOND / 60); }
        assert!((frames(&all, 7, SECOND * 5).unwrap().fps - 60.0).abs() < 0.5);
    }

    #[test]
    fn stutter_lowers_one_percent() {
        let mut all = HashMap::new();
        let mut t = 0;
        for i in 0..300 { t += if i % 100 == 50 { SECOND / 10 } else { SECOND / 60 }; add(&mut all, (1, false, 0), t); }
        assert!((frames(&all, 1, t).unwrap().low.unwrap() - 10.0).abs() < 1.0);
    }
}
