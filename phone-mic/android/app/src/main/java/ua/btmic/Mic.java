package ua.btmic;

import android.annotation.SuppressLint;
import android.content.Context;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.os.Build;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** Один мікрофон, який система дозволяє вибрати. */
final class Mic {
    final int type;
    final String address;
    final String product;
    final String title;
    final String subtitle;

    private Mic(Context c, AudioDeviceInfo d) {
        type = d.getType();
        address = addressOf(d);
        product = String.valueOf(d.getProductName()).trim();
        String kind = c.getString(kindOf(type));
        if (type == AudioDeviceInfo.TYPE_BUILTIN_MIC) {
            int place = placeOf(address);
            title = place != 0 ? c.getString(place) : kind;
            subtitle = place != 0 ? kind : product;
        } else {
            title = product.isEmpty() ? kind : product;
            subtitle = kind;
        }
    }

    /** Лишається сталим після перепідключення, на відміну від AudioDeviceInfo.getId(). */
    String key() {
        return type + "|" + address + "|" + product;
    }

    boolean isBluetooth() {
        return isBluetooth(type);
    }

    boolean matches(AudioDeviceInfo d) {
        return d.getType() == type && addressOf(d).equals(address)
                && String.valueOf(d.getProductName()).trim().equals(product);
    }

    /** Той самий пристрій, але, можливо, з іншою адресою. */
    boolean similar(AudioDeviceInfo d) {
        return d.getType() == type && String.valueOf(d.getProductName()).trim().equals(product);
    }

    /** null, якщо такого мікрофона зараз немає. */
    static Mic find(Context c, String key) {
        for (Mic m : list(c, c.getSystemService(AudioManager.class))) if (m.key().equals(key)) return m;
        return null;
    }

    @SuppressLint("InlinedApi") // на старих Android такого типу просто не буде
    static boolean isBluetooth(int type) {
        return type == AudioDeviceInfo.TYPE_BLUETOOTH_SCO || type == AudioDeviceInfo.TYPE_BLE_HEADSET;
    }

    static List<Mic> list(Context c, AudioManager am) {
        List<Mic> out = new ArrayList<>();
        for (AudioDeviceInfo d : am.getDevices(AudioManager.GET_DEVICES_INPUTS)) add(c, out, d);
        // Деякі телефони показують вхід гарнітури лише після ввімкнення каналу розмови.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            for (AudioDeviceInfo d : am.getAvailableCommunicationDevices()) {
                if (!isBluetooth(d.getType())) continue;
                boolean known = false;
                for (Mic m : out) {
                    known |= m.type == d.getType()
                            && m.product.equals(String.valueOf(d.getProductName()).trim());
                }
                if (!known) add(c, out, d);
            }
        }
        return out;
    }

    private static void add(Context c, List<Mic> out, AudioDeviceInfo d) {
        if (kindOf(d.getType()) == 0) return; // телефонна лінія, FM-радіо тощо – не мікрофони
        Mic mic = new Mic(c, d);
        for (Mic m : out) if (m.key().equals(mic.key())) return;
        out.add(mic);
    }

    static String describe(Context c, AudioDeviceInfo d) {
        return kindOf(d.getType()) == 0 ? String.valueOf(d.getProductName()) : new Mic(c, d).title;
    }

    private static String addressOf(AudioDeviceInfo d) {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.P ? d.getAddress() : "";
    }

    private static int kindOf(int type) {
        switch (type) {
            case AudioDeviceInfo.TYPE_BUILTIN_MIC: return R.string.type_builtin;
            case AudioDeviceInfo.TYPE_BLUETOOTH_SCO: return R.string.type_bluetooth;
            case AudioDeviceInfo.TYPE_BLE_HEADSET: return R.string.type_ble;
            case AudioDeviceInfo.TYPE_WIRED_HEADSET: return R.string.type_wired;
            case AudioDeviceInfo.TYPE_USB_DEVICE:
            case AudioDeviceInfo.TYPE_USB_ACCESSORY:
            case AudioDeviceInfo.TYPE_USB_HEADSET: return R.string.type_usb;
            case AudioDeviceInfo.TYPE_LINE_ANALOG:
            case AudioDeviceInfo.TYPE_LINE_DIGITAL: return R.string.type_line;
            default: return 0;
        }
    }

    private static int placeOf(String address) {
        String a = address.toLowerCase(Locale.ROOT);
        if (a.contains("bottom")) return R.string.place_bottom;
        if (a.contains("back") || a.contains("rear")) return R.string.place_back;
        if (a.contains("top")) return R.string.place_top;
        if (a.contains("front")) return R.string.place_front;
        return 0;
    }
}
