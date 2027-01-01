//! Гучність окремих програм: сеанси звуку Windows, зведені за файлом програми.
use super::hardware::{text, Res};
use super::*;
use crate::panel::Sound;
use std::collections::{BTreeMap, HashMap};
use windows::core::Interface;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};

/// Сталий номер програми: повзунок має пам'ятати свою, навіть коли список змінився.
fn id(key: &str) -> u32 { key.bytes().fold(0x811C_9DC5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) }

/// Обходить усі сеанси на всіх увімкнених виходах: навушники й динаміки можуть грати різне.
fn each(mut f: impl FnMut(&str, &ISimpleAudioVolume) -> windows::core::Result<()>) -> windows::core::Result<()> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let outs = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..outs.GetCount()? {
            let Ok(m) = outs.Item(i).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else { continue };
            let Ok(list) = m.GetSessionEnumerator() else { continue };
            for k in 0..list.GetCount().unwrap_or(0) {
                let mut one = || -> windows::core::Result<()> {
                    let c: IAudioSessionControl2 = list.GetSession(k)?.cast()?;
                    if c.GetState()? == AudioSessionStateExpired { return Ok(()); }
                    let key = if c.IsSystemSoundsSession().0 == 0 { Some(String::new()) } else { path_of(c.GetProcessId()?) };
                    match key { Some(key) => f(&key, &c.cast()?), None => Ok(()) }
                };
                let _ = one(); // програма могла щойно закритися
            }
        }
        Ok(())
    }
}

pub fn read() -> Vec<Sound> {
    let mut all: BTreeMap<String, Sound> = BTreeMap::new();
    let _ = each(|key, v| unsafe {
        let (volume, muted) = ((v.GetMasterVolume()? * 100.0).round() as u8, v.GetMute()?.as_bool());
        let s = all.entry(key.into()).or_insert_with(|| Sound { id: id(key), name: title(key), volume, muted });
        s.volume = s.volume.max(volume);
        s.muted &= muted;
        Ok(())
    });
    let mut all: Vec<_> = all.into_values().collect();
    all.sort_by_key(|s| s.name.to_lowercase());
    all
}

pub fn set(app: u32, volume: Option<u8>, muted: bool) -> Res<()> {
    each(|key, v| unsafe {
        if id(key) != app { return Ok(()); }
        if let Some(n) = volume { v.SetMasterVolume(n as f32 / 100.0, std::ptr::null())?; }
        v.SetMute(muted, std::ptr::null())
    }).map_err(text)
}

fn path_of(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return None; }
        let (mut buf, mut len) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| from_wide(&buf))
    }
}

/// Людська назва: опис із файлу програми, а без нього – ім'я файлу.
fn title(path: &str) -> String {
    static KNOWN: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    if path.is_empty() { return "Звуки Windows".into(); }
    let mut known = KNOWN.lock().unwrap();
    known.get_or_insert_with(HashMap::new).entry(path.into()).or_insert_with(|| unsafe { description(path) }.unwrap_or_else(|| {
        let file = path.rsplit('\\').next().unwrap_or(path);
        file.strip_suffix(".exe").unwrap_or(file).into()
    })).clone()
}

unsafe fn description(path: &str) -> Option<String> {
    let path = wide(path);
    let n = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
    let mut data = vec![0u8; n as usize];
    if n == 0 || GetFileVersionInfoW(path.as_ptr(), 0, n, data.as_mut_ptr() as _) == 0 { return None; }
    let (mut p, mut len) = (std::ptr::null_mut(), 0);
    if VerQueryValueW(data.as_ptr() as _, wide(r"\VarFileInfo\Translation").as_ptr(), &mut p, &mut len) == 0 || len < 4 { return None; }
    let lang = std::ptr::read_unaligned(p as *const [u16; 2]);
    let key = wide(&format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", lang[0], lang[1]));
    if VerQueryValueW(data.as_ptr() as _, key.as_ptr(), &mut p, &mut len) == 0 || len < 2 { return None; }
    let t = from_wide(std::slice::from_raw_parts(p as *const u16, len as usize));
    Some(t.trim().to_string()).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_have_readable_names() {
        assert_eq!(title(""), "Звуки Windows");
        assert_eq!(title(r"C:\Games\none\Mercenary.exe"), "Mercenary");
        assert_ne!(id("a"), id("b"));
        let own = path_of(std::process::id()).unwrap();
        assert!(own.to_lowercase().ends_with(".exe"));
        assert!(!title(&own).is_empty());
    }
}
