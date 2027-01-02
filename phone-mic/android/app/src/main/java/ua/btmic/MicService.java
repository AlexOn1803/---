package ua.btmic;

import android.annotation.SuppressLint;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothServerSocket;
import android.bluetooth.BluetoothSocket;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.media.AudioDeviceInfo;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;
import android.util.Log;

import java.io.Closeable;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.UUID;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.TimeUnit;

/**
 * Чекає на підключення ПК по Bluetooth (RFCOMM) і передає йому звук мікрофона.
 *
 * Протокол: 12 байтів заголовка ("BTM1", частота uint32 LE, резерв uint32),
 * далі безперервний потік PCM 16 біт, моно, little-endian.
 */
@SuppressLint("MissingPermission") // дозволи перевіряє MainActivity до запуску сервісу
public class MicService extends Service {
    /** Той самий UUID прописаний у програмі для Windows. */
    static final UUID SERVICE_UUID = UUID.fromString("7d2f1c5e-3a4b-4c8d-9e60-b7a1c0d2e3f4");

    static final String EXTRA_RATE = "rate";
    static final String EXTRA_VOICE = "voice";
    private static final String ACTION_STOP = "ua.btmic.STOP";
    private static final String CHANNEL = "mic";
    private static final String TAG = "BtMic";
    private static final int NOTIFICATION_ID = 1;
    private static final int CHUNK_MS = 20;
    /** Не більше 200 мс у черзі: якщо Bluetooth не встигає, викидаємо старе, а не копимо затримку. */
    private static final int QUEUE_CHUNKS = 200 / CHUNK_MS;

    // Стан для екрана. Сервіс і екран живуть в одному процесі.
    static volatile boolean running;
    static volatile boolean connected;
    static volatile boolean muted;
    /** Mic.key() вибраного мікрофона, "" = вибирає телефон. Можна міняти під час передачі. */
    static volatile String micKey = "";
    static volatile int level;
    static volatile String status = "";

    private volatile boolean stopping;
    private volatile Closeable current;
    private Thread worker;
    private PowerManager.WakeLock wakeLock;
    private volatile String pcName = "ПК";
    int rate;
    private boolean voice;

    @Override
    public void onCreate() {
        super.onCreate();
        wakeLock = getSystemService(PowerManager.class)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "btmic:stream");
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent == null || ACTION_STOP.equals(intent.getAction())) {
            stopSelf();
            return START_NOT_STICKY;
        }
        if (worker != null) return START_NOT_STICKY;

        rate = intent.getIntExtra(EXTRA_RATE, 24000);
        voice = intent.getBooleanExtra(EXTRA_VOICE, true);

        getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel(CHANNEL, "Передача мікрофона", NotificationManager.IMPORTANCE_LOW));
        setStatus("Запуск…");
        if (Build.VERSION.SDK_INT >= 30) {
            startForeground(NOTIFICATION_ID, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE);
        } else {
            startForeground(NOTIFICATION_ID, notification());
        }

        running = true;
        worker = new Thread(this::serve, "btmic-server");
        worker.start();
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        stopping = true;
        running = false;
        connected = false;
        level = 0;
        closeQuietly(current);
        if (worker != null) worker.interrupt();
        super.onDestroy();
    }

    /** Цикл: чекаємо на ПК → передаємо звук → після розриву чекаємо знову. */
    private void serve() {
        BluetoothAdapter adapter = getSystemService(BluetoothManager.class).getAdapter();
        String problem = "";
        while (!stopping) {
            BluetoothSocket socket = null;
            try {
                if (adapter == null || !adapter.isEnabled()) {
                    setStatus("Bluetooth вимкнено");
                    Thread.sleep(1500);
                    continue;
                }
                setStatus(problem + "Чекаю на підключення ПК…");
                try (BluetoothServerSocket server =
                             adapter.listenUsingRfcommWithServiceRecord("BtMic", SERVICE_UUID)) {
                    current = server;
                    if (stopping) break;
                    socket = server.accept();
                }
                current = socket;
                if (stopping) break;
                String name = socket.getRemoteDevice().getName();
                pcName = name == null ? "ПК" : name;
                connected = true;
                setStatus("Підключено: " + pcName);
                stream(socket.getOutputStream());
            } catch (InterruptedException e) {
                break;
            } catch (Exception e) {
                if (stopping) break;
                Log.w(TAG, "connection ended", e);
                problem = (e instanceof MicInput.MicException ? e.getMessage() : "З'єднання розірвано") + "\n";
                setStatus(problem.trim());
                try {
                    Thread.sleep(1000);
                } catch (InterruptedException ie) {
                    break;
                }
            } finally {
                connected = false;
                level = 0;
                closeQuietly(socket);
            }
        }
    }

    /**
     * Пише звук у Bluetooth. Мікрофоном керує окремий потік, тому під час зміни
     * мікрофона з'єднання живе: ПК тим часом отримує тишу.
     */
    void stream(OutputStream out) throws IOException, InterruptedException {
        out.write(ByteBuffer.allocate(12).order(ByteOrder.LITTLE_ENDIAN)
                .put("BTM1".getBytes(StandardCharsets.US_ASCII)).putInt(rate).putInt(0).array());
        int chunkBytes = rate * CHUNK_MS / 1000 * 2;
        Capture capture = new Capture(chunkBytes);
        Thread thread = new Thread(capture, "btmic-capture");
        wakeLock.acquire();
        try {
            thread.start();
            int emptyMs = 0;
            while (!stopping) {
                byte[] chunk = capture.queue.poll(100, TimeUnit.MILLISECONDS);
                if (capture.error != null) throw new MicInput.MicException(capture.error);
                if (chunk != null) {
                    emptyMs = 0;
                } else if (capture.opening) {
                    chunk = new byte[chunkBytes * (100 / CHUNK_MS)];
                } else if ((emptyMs += 100) >= 2000) {
                    throw new MicInput.MicException("Мікрофон перестав відповідати");
                } else {
                    continue;
                }
                out.write(chunk);
            }
        } finally {
            capture.stopped = true;
            try {
                thread.join(3000); // щоб наступне з'єднання застало мікрофон вільним
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            wakeLock.release();
        }
    }

    /** Читає вибраний мікрофон і відкриває інший, щойно змінився вибір. */
    private final class Capture implements Runnable {
        final ArrayBlockingQueue<byte[]> queue = new ArrayBlockingQueue<>(QUEUE_CHUNKS);
        private final int chunkBytes;
        volatile boolean stopped;
        volatile boolean opening = true;
        volatile String error;

        Capture(int chunkBytes) {
            this.chunkBytes = chunkBytes;
        }

        @Override
        public void run() {
            android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_URGENT_AUDIO);
            while (!stopped) {
                String key = micKey;
                opening = true;
                level = 0;
                try {
                    capture(key);
                } catch (MicInput.MicException | RuntimeException e) {
                    if (stopped || !key.equals(micKey)) continue; // перервано навмисно
                    Log.w(TAG, "microphone failed", e);
                    error = e instanceof MicInput.MicException
                            ? e.getMessage() : "Не вдалося відкрити мікрофон";
                    return;
                }
            }
        }

        private void capture(String key) throws MicInput.MicException {
            Mic mic = null;
            if (!key.isEmpty()) {
                mic = Mic.find(MicService.this, key);
                if (mic == null) throw new MicInput.MicException("Вибраний мікрофон не підключено");
            }
            try (MicInput input = new MicInput(MicService.this, mic, rate, voice,
                    () -> stopped || !key.equals(micKey))) {
                opening = false;
                int graceChunks = input.routeTimeoutMs() / CHUNK_MS;
                String shown = null;
                for (int i = 0; !stopped && key.equals(micKey); i++) {
                    byte[] chunk = new byte[chunkBytes];
                    input.read(chunk, chunkBytes);
                    if (muted) chunk = new byte[chunkBytes]; // тиша, щоб з'єднання не обривалося
                    level = peak(chunk);
                    while (!queue.offer(chunk)) queue.poll();

                    // Телефон може проігнорувати вибір або перемкнутися сам: показуємо правду.
                    if (i % 25 != 0) continue;
                    AudioDeviceInfo now = input.routed();
                    if (now == null || (i < graceChunks && !input.isRoutedRight())) continue;
                    String text = Mic.describe(MicService.this, now);
                    if (!input.isRoutedRight()) text += " (телефон не дав вибраний)";
                    if (!text.equals(shown)) {
                        shown = text;
                        setStatus("Підключено: " + pcName + "\nЗвук: " + text);
                    }
                }
            }
        }
    }

    /** Пікова гучність 0..100. */
    static int peak(byte[] pcm) {
        int max = 0;
        for (int i = 0; i + 1 < pcm.length; i += 2) {
            max = Math.max(max, Math.abs((pcm[i] & 0xff) | (pcm[i + 1] << 8)));
        }
        return max * 100 / 32768;
    }

    private void setStatus(String text) {
        status = text;
        if (!stopping && worker != null) {
            getSystemService(NotificationManager.class).notify(NOTIFICATION_ID, notification());
        }
    }

    private Notification notification() {
        PendingIntent open = PendingIntent.getActivity(this, 0,
                new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        PendingIntent stop = PendingIntent.getService(this, 1,
                new Intent(this, MicService.class).setAction(ACTION_STOP), PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_mic)
                .setContentTitle(getString(R.string.app_name))
                .setContentText(status)
                .setContentIntent(open)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .addAction(new Notification.Action.Builder(null, "Зупинити", stop).build())
                .build();
    }

    private static void closeQuietly(Closeable c) {
        if (c == null) return;
        try {
            c.close();
        } catch (IOException ignored) {
        }
    }
}
