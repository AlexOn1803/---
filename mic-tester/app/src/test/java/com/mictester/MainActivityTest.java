package com.mictester;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.robolectric.Shadows.shadowOf;

import android.Manifest;
import android.content.Context;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.view.View;
import android.view.ViewGroup;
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

import java.util.Arrays;
import java.util.Collections;
import java.util.List;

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

    private static View find(MainActivity a, int text) {
        return find(a.getWindow().getDecorView(), a.getString(text));
    }

    @Test
    public void asksForPermissionFirst() {
        MainActivity a = launch();
        assertNotNull(find(a, R.string.allow_mic));
        assertNull(find(a, R.string.test_all));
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
        MicTest.Result r = new MicTest(RuntimeEnvironment.getApplication()).run(mic, 1, (db, s) -> {});
        assertEquals(MicTest.Status.CONNECT_FAILED, r.status);
        assertEquals(AudioManager.MODE_NORMAL, am.getMode());
    }

    @Test
    public void testAllProducesResultAndUnlocksUi() throws Exception {
        grant();
        shadowOf(am).setInputDevices(Collections.singletonList(builtin("bottom")));
        MainActivity a = launch();
        find(a, R.string.test_all).performClick();
        assertNotNull(find(a, R.string.stop));
        for (int i = 0; i < 300 && find(a, R.string.test_all) == null; i++) {
            Thread.sleep(50);
            shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(100));
        }
        assertNotNull(find(a, R.string.test_all));
        assertNotNull(find(a, R.string.done));
        // Стенд не повідомляє маршрут, тож застосунок не має права сказати «Працює».
        assertNotNull(find(a, R.string.v_unknown_route));
        assertNull(find(a, R.string.v_ok));
    }
}
