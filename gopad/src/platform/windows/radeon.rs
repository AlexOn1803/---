//! Radeon Super Resolution через бібліотеку AMD ADLX, яку ставить драйвер.
//! Порядок функцій узято з офіційних заголовків ADLX (ISystem.h, I3DSettings.h).
use super::*;
use std::ffi::c_void;

type Obj = *mut c_void;

/// Функція номер `n` з таблиці об'єкта COM-подібного вигляду.
unsafe fn method<F: Copy>(o: Obj, n: usize) -> F {
    let table = *(o as *const *const *const c_void);
    std::mem::transmute_copy(&*table.add(n))
}

/// 0 – успіх, 1 і 2 – «вже увімкнено».
fn ok(r: i32) -> bool { (0..=2).contains(&r) }

pub struct Rsr { lib: HMODULE, services: Obj, rsr: Obj }

impl Rsr {
    pub fn open() -> Option<Rsr> {
        unsafe {
            let lib = LoadLibraryExW(wide("amdadlx64.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if lib.is_null() { return None; }
            let mut me = Rsr { lib, services: std::ptr::null_mut(), rsr: std::ptr::null_mut() };
            // Просимо ту версію, яку має сам драйвер: потрібні нам функції є в усіх.
            let version: unsafe extern "C" fn(*mut u64) -> i32 = std::mem::transmute(GetProcAddress(lib, c"ADLXQueryFullVersion".as_ptr() as _)?);
            let init: unsafe extern "C" fn(u64, *mut Obj) -> i32 = std::mem::transmute(GetProcAddress(lib, c"ADLXInitialize".as_ptr() as _)?);
            let (mut v, mut system) = (0, std::ptr::null_mut());
            if !ok(version(&mut v)) || !ok(init(v, &mut system)) || system.is_null() { return None; }
            type Get = unsafe extern "system" fn(Obj, *mut Obj) -> i32;
            // IADLXSystem: 7 – Get3DSettingsServices.
            if !ok(method::<Get>(system, 7)(system, &mut me.services)) || me.services.is_null() { return None; }
            // IADLX3DSettingsServices: 3 спільні, далі 11 – GetRadeonSuperResolution.
            if !ok(method::<Get>(me.services, 14)(me.services, &mut me.rsr)) || me.rsr.is_null() { return None; }
            me.flag(3).filter(|supported| *supported)?;
            Some(me)
        }
    }

    fn flag(&self, n: usize) -> Option<bool> {
        let mut v = 0u8;
        let r = unsafe { method::<unsafe extern "system" fn(Obj, *mut u8) -> i32>(self.rsr, n)(self.rsr, &mut v) };
        ok(r).then_some(v != 0)
    }

    pub fn enabled(&self) -> Option<bool> { self.flag(4) }

    pub fn set(&self, on: bool) -> Result<(), String> {
        let r = unsafe { method::<unsafe extern "system" fn(Obj, u8) -> i32>(self.rsr, 5)(self.rsr, on as u8) };
        if ok(r) { Ok(()) } else { Err(format!("Драйвер AMD не змінив Super Resolution (код {r})")) }
    }
}

impl Drop for Rsr {
    fn drop(&mut self) {
        unsafe {
            for o in [self.rsr, self.services] {
                if !o.is_null() { method::<unsafe extern "system" fn(Obj) -> i32>(o, 1)(o); }
            }
            if let Some(end) = GetProcAddress(self.lib, c"ADLXTerminate".as_ptr() as _) {
                let end: unsafe extern "C" fn() -> i32 = std::mem::transmute(end);
                end();
            }
            FreeLibrary(self.lib);
        }
    }
}
