//! Автозапуск і читання реєстру: напряму через Windows, без прихованих консольних програм.
use super::*;
use windows::core::BSTR;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TaskScheduler, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN};
use windows_sys::Win32::System::Registry::*;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "GoPad";

fn run_value() -> Option<String> {
    let mut buf = [0u16; 2048];
    let mut size = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(NAME).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as _, &mut size) };
    (r == 0).then(|| from_wide(&buf))
}

fn set_run_value(v: Option<&str>) -> bool {
    let (key, name) = (wide(RUN_KEY), wide(NAME));
    unsafe {
        match v {
            Some(v) => { let v = wide(v); RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, v.as_ptr() as _, v.len() as u32 * 2) == 0 }
            None => run_value().is_none() || RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) == 0,
        }
    }
}

/// Число з налаштувань системи.
pub fn system_number(key: &str, name: &str) -> Option<u32> {
    let (mut v, mut size) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut v as *mut u32 as _, &mut size) };
    (r == 0).then_some(v)
}

/// Планувальник Windows. В окремому потоці, бо вікну потрібен інший режим COM.
fn tasks<R: Send + 'static>(f: impl FnOnce(&ITaskFolder) -> windows::core::Result<R> + Send + 'static) -> Option<R> {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        s.Connect(&none, &none, &none, &none)?;
        f(&s.GetFolder(&BSTR::from("\\"))?)
    }).join().ok()?.ok()
}

/// Програма, яку запускає завдання: автозапуск із правами адміністратора, що не питає дозволу щоразу.
fn task_exe(name: &'static str) -> Option<String> {
    tasks(move |f| unsafe {
        let task = f.GetTask(&BSTR::from(name))?;
        // Завдання є, навіть якщо подробиць не дають.
        Ok(task.Xml().map(|x| command(&x.to_string())).unwrap_or_default())
    })
}

fn command(xml: &str) -> String {
    let c = xml.split_once("<Command>").and_then(|(_, r)| r.split_once("</Command>")).map_or("", |(c, _)| c);
    c.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").trim_matches('"').into()
}

fn create_task(name: &'static str, exe: &str) -> bool {
    let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
    let xml = task_xml(exe, &user);
    tasks(move |f| unsafe {
        let none = VARIANT::default();
        f.RegisterTask(&BSTR::from(name), &BSTR::from(xml), TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &none)
            .map(|_| ())
    }).is_some()
}

fn delete_task(name: &'static str) -> bool { tasks(move |f| unsafe { f.DeleteTask(&BSTR::from(name), 0) }).is_some() }

fn task_xml(exe: &str, user: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (exe, user) = (esc(exe), esc(user));
    format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
<Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority></Settings>
<Actions Context="Author"><Exec><Command>"{exe}"</Command><Arguments>--hidden</Arguments></Exec></Actions>
</Task>"#)
}

pub fn autostart() -> bool { run_value().is_some() || task_exe(NAME).is_some() }

/// Файл кожної версії має свою назву, тож автозапуск переводимо на ту, яку відкрили останньою.
pub fn refresh_autostart() { std::thread::spawn(|| if autostart() { let _ = set_autostart(true); }); }

pub fn set_autostart(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
    let cmd = format!("\"{exe}\" --hidden");
    let task = task_exe(NAME);
    let failed = || Err("Не вдалося змінити автозапуск".to_string());
    if is_admin() {
        // Обидва способи разом запускали б програму двічі.
        if !on { return if (task.is_none() || delete_task(NAME)) && set_run_value(None) { Ok(()) } else { failed() }; }
        // Уже налаштоване щоразу не переписуємо.
        if task.is_some_and(|t| t.eq_ignore_ascii_case(&exe)) || create_task(NAME, &exe) { set_run_value(None); return Ok(()); }
    } else if task.is_some() {
        return Err("Автозапуск має права адміністратора. Щоб змінити його, перезапустіть GoPad як адміністратор".into());
    }
    if on && run_value().as_deref() == Some(&cmd) { return Ok(()); }
    if set_run_value(on.then_some(&cmd)) { Ok(()) } else { failed() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_xml_escapes_the_path() {
        let x = task_xml(r"C:\A & B\GoPad.exe", r"PC\me");
        assert!(x.contains(r#"<Command>"C:\A &amp; B\GoPad.exe"</Command>"#) && x.contains("HighestAvailable"));
        assert_eq!(command(&x), r"C:\A & B\GoPad.exe");
        assert_eq!(command("<Exec><Command>C:\\a.exe</Command></Exec>"), "C:\\a.exe");
        assert_eq!(command("<Exec/>"), "");
    }

    #[test]
    fn task_comes_and_goes() {
        const T: &str = "GoPadTest";
        delete_task(T);
        assert_eq!(task_exe(T), None);
        assert!(create_task(T, r"C:\A & B\GoPad.exe"));
        // Wine не зберігає <Command>, тому тут лише те, що завдання є.
        assert!(task_exe(T).is_some());
        assert!(create_task(T, r"C:\GoPad-2.exe"));
        assert!(task_exe(T).is_some());
        assert!(delete_task(T));
        assert_eq!(task_exe(T), None);
    }

    #[test]
    fn run_value_comes_and_goes() {
        assert!(set_run_value(Some("\"C:\\їжак.exe\" --hidden")));
        assert_eq!(run_value().as_deref(), Some("\"C:\\їжак.exe\" --hidden"));
        assert!(set_run_value(None) && run_value().is_none() && set_run_value(None));
    }
}
