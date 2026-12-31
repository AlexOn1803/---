//! Wi-Fi і Bluetooth у Пульті: стан, команди й правила. Із системою говорить
//! `platform/windows/links.rs`.
#![cfg_attr(not(windows), allow(dead_code))]

/// Як мережа захищена.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Lock {
    #[default] Open,
    /// Відкрита, але із шифруванням (OWE).
    Owe,
    Wpa, Wpa2, Wpa3,
    /// Корпоративний вхід або застарілий WEP: таке вміють лише параметри Windows.
    Other,
}

impl Lock {
    pub fn needs_key(self) -> bool { matches!(self, Lock::Wpa | Lock::Wpa2 | Lock::Wpa3) }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub ssid: Vec<u8>,
    pub lock: Lock,
    /// Старе шифрування TKIP замість AES.
    pub tkip: bool,
    /// 0…100.
    pub signal: u32,
    pub connected: bool,
    /// Назва збереженого профілю Windows.
    pub profile: Option<String>,
}

impl Net {
    pub fn name(&self) -> String { String::from_utf8_lossy(&self.ssid).into_owned() }

    /// Профіль, за яким Windows підключиться й запам’ятає мережу.
    pub fn xml(&self, key: &str) -> String {
        let hex: String = self.ssid.iter().map(|b| format!("{b:02X}")).collect();
        let auth = match self.lock { Lock::Wpa => "WPAPSK", Lock::Wpa2 => "WPA2PSK", Lock::Wpa3 => "WPA3SAE", Lock::Owe => "OWE", _ => "open" };
        let cipher = if matches!(self.lock, Lock::Open | Lock::Other) { "none" } else if self.tkip { "TKIP" } else { "AES" };
        let shared = if !self.lock.needs_key() { String::new() } else {
            let kind = if key.len() == 64 { "networkKey" } else { "passPhrase" };
            format!("<sharedKey><keyType>{kind}</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", escape(key))
        };
        format!("<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{}</name>\
            <SSIDConfig><SSID><hex>{hex}</hex></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode>\
            <MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{cipher}</encryption><useOneX>false</useOneX>\
            </authEncryption>{shared}</security></MSM></WLANProfile>", escape(&self.name()))
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Пароль WPA: 8–63 друковані символи ASCII або 64 шістнадцяткові цифри.
pub fn key_ok(key: &str) -> bool {
    match key.len() {
        8..=63 => key.bytes().all(|b| (0x20..0x7F).contains(&b)),
        64 => key.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    }
}

/// Одна мережа – один рядок: точок доступу й профілів у неї буває кілька.
pub fn tidy(all: Vec<Net>) -> Vec<Net> {
    let mut out: Vec<Net> = vec![];
    for n in all.into_iter().filter(|n| n.ssid.iter().any(|b| *b != 0)) {
        match out.iter_mut().find(|o| o.ssid == n.ssid) {
            Some(o) => {
                let signal = o.signal.max(n.signal);
                if (n.connected, n.profile.is_some()) > (o.connected, o.profile.is_some()) { *o = n; }
                o.signal = signal;
            }
            None => out.push(n),
        }
    }
    // Сигнал увесь час трохи коливається, тож порівнюємо поділки, а не відсотки: рядки не стрибають під пальцем.
    out.sort_by_key(|n| (!n.connected, n.profile.is_none(), std::cmp::Reverse(n.signal / 25), n.name().to_lowercase()));
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dev {
    pub id: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    /// Клас пристрою Bluetooth: 1 – комп’ютер, 2 – телефон, 4 – звук, 5 – керування.
    pub class: u32,
    /// Спільний номер усіх частин пристрою; за ним знаходимо його звук.
    pub container: u128,
}

impl Dev {
    /// Адреса – кінець номера: «Bluetooth#Bluetooth…-aa:bb:cc:dd:ee:ff».
    fn address(&self) -> &str { self.id.rsplit('-').next().unwrap_or(&self.id) }
}

/// Без безіменних і подвоєних: навушники часто видно і як звичайні, і як Low Energy.
pub fn tidy_devices<'a>(all: impl Iterator<Item = &'a Dev>) -> Vec<Dev> {
    let mut all: Vec<&Dev> = all.filter(|d| !d.name.trim().is_empty()).collect();
    all.sort_by_key(|d| (!d.paired, !d.connected, d.id.starts_with("BluetoothLE"), d.name.to_lowercase(), &d.id));
    let mut out: Vec<Dev> = vec![];
    for d in all { if !out.iter().any(|o| o.address() == d.address()) { out.push(d.clone()); } }
    out
}

/// Про що пристрій просить під час створення пари.
#[derive(Clone, Debug, PartialEq)]
pub enum Prompt {
    /// Чи збігається код з тим, що на пристрої.
    Match(String),
    /// Код треба набрати на самому пристрої.
    Show(String),
    /// Код пристрою треба ввести тут.
    Enter,
}

#[derive(Clone, Debug, Default)]
pub struct Links {
    pub nets: Vec<Net>,
    pub devs: Vec<Dev>,
    pub searching: bool,
    /// Windows 11 ховає мережі, поки вимкнено доступ до розташування.
    pub denied: bool,
    /// Що зараз підключаємо: назва мережі або номер пристрою.
    pub busy: Option<String>,
    pub error: Option<String>,
    pub prompt: Option<Prompt>,
    /// Підключитися не вийшло: треба (інший) пароль до цієї мережі.
    pub ask_key: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkCmd {
    Search,
    /// Без пароля – за збереженим профілем або до відкритої мережі.
    Join(Vec<u8>, Option<String>),
    Leave,
    Forget(Vec<u8>),
    Pair(String), Unpair(String),
    /// Увімкнути або вимкнути звʼязок зі спареним пристроєм.
    Link(String, bool),
    Answer(bool), Pin(String),
}

#[cfg(any(test, debug_assertions))]
pub fn demo() -> Links {
    let net = |n: &str, lock, signal, connected, saved: bool| Net { ssid: n.into(), lock, signal, connected,
        profile: saved.then(|| n.to_string()), ..Default::default() };
    let dev = |n: &str, class, paired, connected| Dev { id: format!("Bluetooth#Bluetooth0-{n}"), name: n.into(), class, paired, connected, container: 1 };
    Links {
        nets: vec![net("Дім 5G", Lock::Wpa2, 90, true, true), net("Телефон", Lock::Wpa3, 60, false, true),
            net("TP-Link_4F2A", Lock::Wpa2, 45, false, false), net("Кавʼярня", Lock::Open, 20, false, false), net("Офіс", Lock::Other, 10, false, false)],
        devs: vec![dev("Навушники", 4, true, true), dev("Миша", 5, true, false), dev("Телефон", 2, false, false)],
        searching: true, ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(n: &str, signal: u32, connected: bool, profile: Option<&str>) -> Net {
        Net { ssid: n.into(), signal, connected, profile: profile.map(Into::into), ..Default::default() }
    }

    #[test]
    fn each_network_once_connected_and_saved_first() {
        let v = tidy(vec![net("b", 90, false, None), net("a", 30, false, None), net("a", 20, true, Some("a")),
            net("", 99, false, None), net("\0\0", 99, false, None), net("c", 5, false, Some("c")), net("d", 95, false, None)]);
        assert_eq!(v.iter().map(|n| n.name()).collect::<Vec<_>>(), ["a", "c", "b", "d"]);
        assert!(v[0].connected && v[0].profile.is_some() && v[0].signal == 30);
    }

    #[test]
    fn profile_is_safe_for_any_name_and_password() {
        let n = Net { ssid: "A<&\"é".into(), lock: Lock::Wpa2, ..Default::default() };
        let x = n.xml("p<a>&ss'w\"d");
        assert!(x.contains("<name>A&lt;&amp;&quot;é</name>") && x.contains("<hex>413C2622C3A9</hex>"));
        assert!(x.contains("<keyMaterial>p&lt;a&gt;&amp;ss&apos;w&quot;d</keyMaterial>") && x.contains("passPhrase") && x.contains(">AES<"));
        assert!(n.xml(&"a".repeat(64)).contains("networkKey"));
        let open = Net { lock: Lock::Open, ..n.clone() }.xml("");
        assert!(open.contains(">open<") && open.contains(">none<") && !open.contains("sharedKey"));
        assert!(Net { lock: Lock::Wpa3, ..n }.xml("12345678").contains("WPA3SAE"));
    }

    #[test]
    fn password_rules() {
        assert!(!key_ok("1234567") && key_ok("12345678") && key_ok(&"x".repeat(63)));
        assert!(!key_ok(&"x".repeat(64)) && key_ok(&"aF".repeat(32)) && !key_ok(&"1".repeat(65)) && !key_ok("пароль"));
    }

    #[test]
    fn dual_mode_device_is_listed_once() {
        let d = |id: &str, name: &str, paired| Dev { id: id.into(), name: name.into(), paired, ..Default::default() };
        let all = [d("BluetoothLE#BluetoothLE00:11-aa:bb", "Buds", false), d("Bluetooth#Bluetooth00:11-aa:bb", "Buds", false),
            d("Bluetooth#Bluetooth00:11-cc:dd", " ", false), d("BluetoothLE#BluetoothLE00:11-ee:ff", "Mouse", true)];
        let v = tidy_devices(all.iter());
        assert_eq!(v.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Mouse", "Buds"]);
        assert!(v[1].id.starts_with("Bluetooth#"));
    }
}
