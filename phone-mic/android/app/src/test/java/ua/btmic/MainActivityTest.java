package ua.btmic;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.robolectric.Shadows.shadowOf;

import android.Manifest;
import android.content.Context;
import android.os.Looper;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.view.View;
import android.view.ViewGroup;
import android.widget.RadioButton;
import android.widget.TextView;

import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.RuntimeEnvironment;
import org.robolectric.annotation.Config;
import org.robolectric.shadows.AudioDeviceInfoBuilder;
import org.robolectric.util.ReflectionHelpers;
import org.robolectric.util.ReflectionHelpers.ClassParameter;

import java.io.OutputStream;
import java.time.Duration;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

@RunWith(RobolectricTestRunner.class)
@Config(sdk = 34)
public class MainActivityTest {
    private AudioManager am;

    // AudioDeviceInfoBuilder не вміє створювати вбудований мікрофон, тому робимо його напряму.
    @SuppressWarnings({"unchecked", "rawtypes"})
    static AudioDeviceInfo builtin(String address) {
        try {
            Class handleClass = Class.forName("android.media.AudioHandle");
            Class portClass = Class.forName("android.media.AudioDevicePort");
            Class gains = Class.forName("[Landroid.media.AudioGain;");
            Object handle = ReflectionHelpers.callConstructor(handleClass,
                    ClassParameter.from(int.class, address.hashCode()));
            int[] none = {};
            Object port = ReflectionHelpers.callConstructor(portClass,
                    ClassParameter.from(handleClass, handle),
                    ClassParameter.from(String.class, "Phone"),
                    ClassParameter.from(int[].class, none), ClassParameter.from(int[].class, none),
                    ClassParameter.from(int[].class, none), ClassParameter.from(int[].class, none),
                    ClassParameter.from(gains, null),
                    ClassParameter.from(int.class, 0x80000004), // DEVICE_IN_BUILTIN_MIC
                    ClassParameter.from(String.class, address),
                    ClassParameter.from(int[].class, none), ClassParameter.from(int[].class, none));
            return ReflectionHelpers.callConstructor(AudioDeviceInfo.class,
                    ClassParameter.from(portClass, port));
        } catch (ClassNotFoundException e) {
            throw new AssertionError(e);
        }
    }

    private static AudioDeviceInfo device(int type) {
        return AudioDeviceInfoBuilder.newBuilder().setType(type).build();
    }

    @Before
    public void setUp() {
        MicService.micKey = "";
        am = (AudioManager) RuntimeEnvironment.getApplication().getSystemService(Context.AUDIO_SERVICE);
    }

    private void grant() {
        shadowOf(RuntimeEnvironment.getApplication()).grantPermissions(Manifest.permission.RECORD_AUDIO);
    }

    private static MainActivity launch() {
        return Robolectric.buildActivity(MainActivity.class).setup().get();
    }

    private static View find(View v, String text) {
        if (v instanceof TextView && ((TextView) v).getText().toString().equals(text)) return v;
        if (v instanceof ViewGroup) {
            for (int i = 0; i < ((ViewGroup) v).getChildCount(); i++) {
                View found = find(((ViewGroup) v).getChildAt(i), text);
                if (found != null) return found;
            }
        }
        return null;
    }

    private static View find(MainActivity a, String text) {
        return find(a.getWindow().getDecorView(), text);
    }

    @Test
    public void listsMicrophonesAndSkipsPhoneLine() {
        shadowOf(am).setInputDevices(Arrays.asList(builtin("bottom"), builtin("back"),
                device(AudioDeviceInfo.TYPE_TELEPHONY), device(AudioDeviceInfo.TYPE_BLUETOOTH_SCO)));
        List<Mic> mics = Mic.list(RuntimeEnvironment.getApplication(), am);
        assertEquals(3, mics.size());
        assertEquals("Нижній мікрофон", mics.get(0).title);
        assertEquals("Задній мікрофон", mics.get(1).title);
        assertTrue(mics.get(2).isBluetooth());
    }

    @Test
    public void bluetoothAppearsWithoutDuplicates() {
        AudioDeviceInfo sco = device(AudioDeviceInfo.TYPE_BLUETOOTH_SCO);
        shadowOf(am).setAvailableCommunicationDevices(Collections.singletonList(sco));
        shadowOf(am).setInputDevices(Collections.emptyList());
        assertEquals(1, Mic.list(RuntimeEnvironment.getApplication(), am).size());
        shadowOf(am).setInputDevices(Collections.singletonList(sco));
        assertEquals(1, Mic.list(RuntimeEnvironment.getApplication(), am).size());
    }

    @Test
    public void missingBluetoothFailsAndRestoresMode() {
        shadowOf(am).setInputDevices(
                Collections.singletonList(device(AudioDeviceInfo.TYPE_BLUETOOTH_SCO)));
        Mic mic = Mic.list(RuntimeEnvironment.getApplication(), am).get(0);
        shadowOf(am).setAvailableCommunicationDevices(Collections.emptyList());
        MicTest.Result r = new MicTest().run(RuntimeEnvironment.getApplication(), mic, 16000, false, 1, (l, s) -> {});
        assertTrue(r.error, r.error.startsWith("Не вдалося підключити звук Bluetooth"));
        assertEquals(AudioManager.MODE_NORMAL, am.getMode());
    }

    @Test
    public void choiceIsRememberedEvenWhenUnplugged() {
        shadowOf(am).setInputDevices(Arrays.asList(builtin("bottom"), builtin("back")));
        find(launch(), "Задній мікрофон").performClick();
        String key = MicService.micKey;
        assertTrue(key, key.contains("back"));

        MicService.micKey = "";
        shadowOf(am).setInputDevices(Collections.singletonList(builtin("bottom")));
        MainActivity a = launch();
        assertEquals(key, MicService.micKey);
        assertTrue(((RadioButton) find(a, "Задній мікрофон")).isChecked());
        assertNotNull(find(a, "Не підключено"));
    }

    @Test
    public void testRecordsAndOffersPlayback() throws Exception {
        shadowOf(RuntimeEnvironment.getApplication()).grantPermissions(Manifest.permission.RECORD_AUDIO);
        shadowOf(am).setInputDevices(Collections.singletonList(builtin("bottom")));
        MainActivity a = launch();
        ViewGroup card = (ViewGroup) find(a, "Нижній мікрофон").getParent();
        find(card, "Перевірити").performClick();
        assertNotNull(find(a, "Зупинити"));
        for (int i = 0; i < 200 && find(a, "Прослухати") == null; i++) {
            Thread.sleep(20);
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(100));
        }
        // Стенд не повідомляє маршрут, тож програма не має права сказати «Працює».
        assertNull(find(a, "Працює"));
        // Саме відтворення тут не перевірити: Robolectric не підтримує AudioTrack.MODE_STATIC.
        assertNotNull(find(a, "Прослухати"));
    }

    @Test
    public void startAsksAboutBatteryOnceThenRuns() {
        shadowOf(RuntimeEnvironment.getApplication()).grantPermissions(
                Manifest.permission.RECORD_AUDIO, Manifest.permission.BLUETOOTH_CONNECT);
        shadowOf(android.bluetooth.BluetoothAdapter.getDefaultAdapter()).setEnabled(true);
        MainActivity a = launch();
        find(a, "Увімкнути мікрофон").performClick();
        android.content.Intent ask = shadowOf(a).getNextStartedActivity();
        assertEquals(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, ask.getAction());
        assertNull(shadowOf(a).getNextStartedService());

        shadowOf(a).receiveResult(ask, android.app.Activity.RESULT_CANCELED, null);
        assertEquals(MicService.class.getName(),
                shadowOf(a).getNextStartedService().getComponent().getClassName());
        assertNull(shadowOf(a).getNextStartedActivity());
    }

    @Test
    public void switchingMicrophoneKeepsStream() throws Exception {
        shadowOf(am).setInputDevices(Arrays.asList(builtin("bottom"), builtin("back")));
        List<Mic> mics = Mic.list(RuntimeEnvironment.getApplication(), am);
        MicService service = Robolectric.buildService(MicService.class).create().get();
        service.rate = 16000;
        MicService.micKey = mics.get(0).key();
        AtomicInteger bytes = new AtomicInteger();
        AtomicReference<Exception> end = new AtomicReference<>();
        Thread t = new Thread(() -> {
            try {
                service.stream(new OutputStream() {
                    @Override public void write(int b) { bytes.incrementAndGet(); }
                    @Override public void write(byte[] b, int off, int len) { bytes.addAndGet(len); }
                });
            } catch (Exception e) {
                end.set(e);
            }
        });
        t.start();
        Thread.sleep(300);
        MicService.micKey = mics.get(1).key();
        Thread.sleep(300);
        int before = bytes.get();
        Thread.sleep(300);
        assertNull(end.get());
        assertTrue("потік триває", bytes.get() > before && before > 12);

        MicService.micKey = "нема такого";
        t.join(5000);
        assertEquals("Вибраний мікрофон не підключено", end.get().getMessage());
    }
}
