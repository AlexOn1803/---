package com.mictester;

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

import java.util.Arrays;

/** Записує звук з одного вибраного мікрофона. run() блокує потік, тому викликати у фоні. */
final class MicTest {
    enum Status { DONE, REROUTED, UNKNOWN_ROUTE, CONNECT_FAILED, OPEN_FAILED, CANCELLED }

    static final class Result {
        final Status status;
        LevelAnalyzer.Report report;
        short[] pcm;
        int sampleRate;
        String actualDevice;

        Result(Status status) {
            this.status = status;
        }
    }

    interface Listener {
        void onLevel(double db, int secondsLeft);
    }

    private static final int CONNECT_TIMEOUT_MS = 8000;
    private static final int ROUTE_TIMEOUT_MS = 4000;

    private final Context context;
    private final AudioManager am;
    private volatile boolean cancelled;

    MicTest(Context context) {
        this.context = context.getApplicationContext();
        am = (AudioManager) this.context.getSystemService(Context.AUDIO_SERVICE);
    }

    void cancel() {
        cancelled = true;
    }

    boolean isCancelled() {
        return cancelled;
    }

    Result run(Mic mic, int seconds, Listener listener) {
        if (!mic.isBluetooth()) return record(mic, seconds, listener);
        int oldMode = am.getMode();
        try {
            am.setMode(AudioManager.MODE_IN_COMMUNICATION);
            if (!connectBluetooth(mic)) {
                return new Result(cancelled ? Status.CANCELLED : Status.CONNECT_FAILED);
            }
            return record(mic, seconds, listener);
        } finally {
            disconnectBluetooth();
            am.setMode(oldMode);
        }
    }

    // Мікрофон Bluetooth працює лише через канал розмови (HFP/LE Audio): його треба ввімкнути.
    @SuppressWarnings("deprecation")
    private boolean connectBluetooth(Mic mic) {
        long deadline = SystemClock.elapsedRealtime() + CONNECT_TIMEOUT_MS;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            AudioDeviceInfo target = null;
            for (AudioDeviceInfo d : am.getAvailableCommunicationDevices()) {
                if (d.getType() != mic.type) continue;
                if (mic.matches(d)) {
                    target = d;
                    break;
                }
                if (String.valueOf(d.getProductName()).trim().equals(mic.product)) target = d;
            }
            if (target == null || !am.setCommunicationDevice(target)) return false;
            while (!cancelled && SystemClock.elapsedRealtime() < deadline) {
                AudioDeviceInfo now = am.getCommunicationDevice();
                if (now != null && now.getId() == target.getId()) return true;
                SystemClock.sleep(100);
            }
            return false;
        }
        if (!am.isBluetoothScoAvailableOffCall()) return false;
        am.startBluetoothSco();
        am.setBluetoothScoOn(true);
        IntentFilter filter = new IntentFilter(AudioManager.ACTION_SCO_AUDIO_STATE_UPDATED);
        while (!cancelled && SystemClock.elapsedRealtime() < deadline) {
            Intent state = context.registerReceiver(null, filter); // останній відомий стан
            if (state != null && state.getIntExtra(AudioManager.EXTRA_SCO_AUDIO_STATE, -1)
                    == AudioManager.SCO_AUDIO_STATE_CONNECTED) return true;
            SystemClock.sleep(100);
        }
        return false;
    }

    @SuppressWarnings("deprecation")
    private void disconnectBluetooth() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            am.clearCommunicationDevice();
        } else {
            am.setBluetoothScoOn(false);
            am.stopBluetoothSco();
        }
    }

    private AudioDeviceInfo findInput(Mic mic) {
        AudioDeviceInfo similar = null;
        for (AudioDeviceInfo d : am.getDevices(AudioManager.GET_DEVICES_INPUTS)) {
            if (mic.matches(d)) return d;
            // Адреса Bluetooth-входу може відрізнятися від адреси каналу розмови.
            if (mic.isBluetooth() && d.getType() == mic.type
                    && String.valueOf(d.getProductName()).trim().equals(mic.product)) similar = d;
        }
        return similar;
    }

    private AudioDeviceInfo waitForInput(Mic mic) {
        long deadline = SystemClock.elapsedRealtime() + (mic.isBluetooth() ? ROUTE_TIMEOUT_MS : 0);
        AudioDeviceInfo d;
        while ((d = findInput(mic)) == null && !cancelled
                && SystemClock.elapsedRealtime() < deadline) SystemClock.sleep(100);
        return d;
    }

    @SuppressLint("MissingPermission") // дозвіл перевіряє MainActivity
    private static AudioRecord open(boolean bluetooth) {
        int[] rates = bluetooth ? new int[] {16000, 8000} : new int[] {48000, 44100, 16000, 8000};
        for (int rate : rates) {
            int min = AudioRecord.getMinBufferSize(rate, AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT);
            if (min <= 0) continue;
            try {
                AudioRecord r = new AudioRecord(MediaRecorder.AudioSource.MIC, rate,
                        AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
                        Math.max(min * 2, rate / 2));
                if (r.getState() == AudioRecord.STATE_INITIALIZED) return r;
                r.release();
            } catch (IllegalArgumentException | SecurityException ignored) {
                // пробуємо наступну частоту
            }
        }
        return null;
    }

    private Result record(Mic mic, int seconds, Listener listener) {
        AudioDeviceInfo device = waitForInput(mic);
        if (cancelled) return new Result(Status.CANCELLED);
        AudioRecord rec = device == null ? null : open(mic.isBluetooth());
        if (rec == null) return new Result(Status.OPEN_FAILED);
        try {
            rec.setPreferredDevice(device);
            rec.startRecording();
            if (rec.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) {
                return new Result(Status.OPEN_FAILED);
            }
            int rate = rec.getSampleRate();
            short[] chunk = new short[rate / 20];

            // Маршрут установлюється не одразу; запис до цього міг іти з іншого мікрофона.
            long deadline = SystemClock.elapsedRealtime() + (mic.isBluetooth() ? ROUTE_TIMEOUT_MS : 1000);
            AudioDeviceInfo routed;
            while (true) {
                if (cancelled) return new Result(Status.CANCELLED);
                if (rec.read(chunk, 0, chunk.length) < 0) return new Result(Status.OPEN_FAILED);
                routed = rec.getRoutedDevice();
                if (routed != null && routed.getId() == device.getId()) break;
                if (SystemClock.elapsedRealtime() >= deadline) break;
            }

            short[] pcm = new short[rate * seconds];
            int size = 0;
            while (!cancelled && size < pcm.length) {
                int n = rec.read(chunk, 0, Math.min(chunk.length, pcm.length - size));
                if (n <= 0) return new Result(Status.OPEN_FAILED);
                System.arraycopy(chunk, 0, pcm, size, n);
                size += n;
                AudioDeviceInfo now = rec.getRoutedDevice();
                // Запамʼятовуємо підміну, навіть якщо вона сталася посеред запису.
                if (routed != null && routed.getId() == device.getId()) routed = now;
                listener.onLevel(LevelAnalyzer.rmsDb(chunk, 0, n),
                        (pcm.length - size + rate - 1) / rate);
            }
            if (size < rate) return new Result(Status.CANCELLED);

            Status status = routed == null ? Status.UNKNOWN_ROUTE
                    : routed.getId() == device.getId() ? Status.DONE : Status.REROUTED;
            Result result = new Result(status);
            result.pcm = Arrays.copyOf(pcm, size);
            result.sampleRate = rate;
            result.report = LevelAnalyzer.analyze(result.pcm, rate);
            if (routed != null) result.actualDevice = Mic.describe(context, routed);
            return result;
        } catch (IllegalStateException e) {
            return new Result(Status.OPEN_FAILED);
        } finally {
            rec.release();
        }
    }
}
