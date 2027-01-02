package ua.btmic;

import android.annotation.SuppressLint;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.media.AudioDeviceInfo;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioRecord;
import android.media.MediaRecorder;
import android.os.Build;
import android.os.SystemClock;

import java.io.IOException;
import java.util.function.BooleanSupplier;

/** Відкритий мікрофон: вибраний або (mic == null) той, що обере сам телефон. */
final class MicInput implements AutoCloseable {
    static final class MicException extends IOException {
        MicException(String message) {
            super(message);
        }
    }

    private static final int CONNECT_TIMEOUT_MS = 8000;
    private static final int ROUTE_TIMEOUT_MS = 4000;

    private final Context context;
    private final AudioManager am;
    private final Mic mic;
    private final BooleanSupplier cancelled;
    private AudioDeviceInfo device;
    private AudioRecord record;
    private boolean bluetoothOn;
    private int oldMode;

    /** Блокує потік, поки мікрофон відкривається (Bluetooth: до 12 с). */
    MicInput(Context context, Mic mic, int rate, boolean voice, BooleanSupplier cancelled)
            throws MicException {
        this.context = context.getApplicationContext();
        this.am = this.context.getSystemService(AudioManager.class);
        this.mic = mic;
        this.cancelled = cancelled;
        try {
            open(rate, voice);
        } catch (MicException | RuntimeException e) {
            close();
            throw e;
        }
    }

    @SuppressLint("MissingPermission") // дозвіл перевіряє MainActivity
    private void open(int rate, boolean voice) throws MicException {
        if (mic != null) {
            if (mic.isBluetooth()) connectBluetooth();
            device = waitForInput();
            if (device == null) throw new MicException("Мікрофон не підключено: " + mic.title);
        }
        int min = AudioRecord.getMinBufferSize(rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
        if (min <= 0) throw new MicException("Телефон не підтримує цю якість, вибери іншу");
        record = new AudioRecord(
                voice ? MediaRecorder.AudioSource.VOICE_COMMUNICATION : MediaRecorder.AudioSource.MIC,
                rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
                Math.max(min, rate * 2 * 80 / 1000));
        if (record.getState() != AudioRecord.STATE_INITIALIZED) {
            throw new MicException("Не вдалося відкрити мікрофон");
        }
        if (device != null) record.setPreferredDevice(device);
        record.startRecording();
        if (record.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) {
            throw new MicException("Мікрофон зайнятий іншою програмою");
        }
    }

    /** Читає рівно length байтів. */
    void read(byte[] buffer, int length) throws MicException {
        for (int n = 0; n < length; ) {
            int r = record.read(buffer, n, length - n);
            if (r <= 0) throw new MicException("Мікрофон перестав відповідати");
            n += r;
        }
    }

    /** Звідки насправді йде звук; null, якщо телефон ще не повідомив. */
    AudioDeviceInfo routed() {
        return record.getRoutedDevice();
    }

    boolean isRoutedRight() {
        AudioDeviceInfo now = routed();
        return device == null || (now != null && now.getId() == device.getId());
    }

    int routeTimeoutMs() {
        return mic != null && mic.isBluetooth() ? ROUTE_TIMEOUT_MS : 1000;
    }

    @Override
    public void close() {
        if (record != null) record.release();
        record = null;
        if (bluetoothOn) disconnectBluetooth();
        bluetoothOn = false;
    }

    // Мікрофон Bluetooth працює лише через канал розмови (HFP/LE Audio): його треба ввімкнути.
    @SuppressWarnings("deprecation")
    private void connectBluetooth() throws MicException {
        oldMode = am.getMode();
        bluetoothOn = true;
        am.setMode(AudioManager.MODE_IN_COMMUNICATION);
        long deadline = SystemClock.elapsedRealtime() + CONNECT_TIMEOUT_MS;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            AudioDeviceInfo target = null;
            for (AudioDeviceInfo d : am.getAvailableCommunicationDevices()) {
                if (mic.matches(d)) {
                    target = d;
                    break;
                }
                if (mic.similar(d)) target = d;
            }
            if (target != null && am.setCommunicationDevice(target)) {
                while (!cancelled.getAsBoolean() && SystemClock.elapsedRealtime() < deadline) {
                    AudioDeviceInfo now = am.getCommunicationDevice();
                    if (now != null && now.getId() == target.getId()) return;
                    SystemClock.sleep(100);
                }
            }
        } else if (am.isBluetoothScoAvailableOffCall()) {
            am.startBluetoothSco();
            am.setBluetoothScoOn(true);
            IntentFilter filter = new IntentFilter(AudioManager.ACTION_SCO_AUDIO_STATE_UPDATED);
            while (!cancelled.getAsBoolean() && SystemClock.elapsedRealtime() < deadline) {
                Intent state = context.registerReceiver(null, filter); // останній відомий стан
                if (state != null && state.getIntExtra(AudioManager.EXTRA_SCO_AUDIO_STATE, -1)
                        == AudioManager.SCO_AUDIO_STATE_CONNECTED) return;
                SystemClock.sleep(100);
            }
        }
        throw new MicException("Не вдалося підключити звук Bluetooth: " + mic.title);
    }

    @SuppressWarnings("deprecation")
    private void disconnectBluetooth() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            am.clearCommunicationDevice();
        } else {
            am.setBluetoothScoOn(false);
            am.stopBluetoothSco();
        }
        am.setMode(oldMode);
    }

    private AudioDeviceInfo waitForInput() {
        long deadline = SystemClock.elapsedRealtime() + (mic.isBluetooth() ? ROUTE_TIMEOUT_MS : 0);
        while (true) {
            AudioDeviceInfo similar = null;
            for (AudioDeviceInfo d : am.getDevices(AudioManager.GET_DEVICES_INPUTS)) {
                if (mic.matches(d)) return d;
                // Адреса Bluetooth-входу може відрізнятися від адреси каналу розмови.
                if (mic.isBluetooth() && mic.similar(d)) similar = d;
            }
            if (similar != null || cancelled.getAsBoolean()
                    || SystemClock.elapsedRealtime() >= deadline) return similar;
            SystemClock.sleep(100);
        }
    }
}
