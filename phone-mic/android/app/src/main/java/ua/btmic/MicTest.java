package ua.btmic;

import android.content.Context;
import android.media.AudioDeviceInfo;
import android.os.SystemClock;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Arrays;

/** Записує кілька секунд з одного мікрофона, щоб прослухати. run() блокує потік. */
final class MicTest {
    static final class Result {
        /** Текст помилки або null. */
        String error;
        /** Назва іншого мікрофона, якщо телефон проігнорував вибір. */
        String rerouted;
        LevelAnalyzer.Report report;
        short[] pcm;
        int rate;
    }

    interface Listener {
        void onProgress(int level, int secondsLeft);
    }

    private volatile boolean cancelled;

    void cancel() {
        cancelled = true;
    }

    Result run(Context context, Mic mic, int rate, boolean voice, int seconds, Listener listener) {
        Result result = new Result();
        result.rate = rate;
        try (MicInput input = new MicInput(context, mic, rate, voice, () -> cancelled)) {
            byte[] chunk = new byte[rate / 20 * 2];
            // Маршрут установлюється не одразу; до цього звук міг іти з іншого мікрофона.
            long deadline = SystemClock.elapsedRealtime() + input.routeTimeoutMs();
            do {
                input.read(chunk, chunk.length);
            } while (!cancelled && !input.isRoutedRight() && SystemClock.elapsedRealtime() < deadline);

            short[] pcm = new short[rate * seconds];
            int size = 0;
            boolean right = true;
            AudioDeviceInfo actual = null;
            while (!cancelled && size < pcm.length) {
                input.read(chunk, chunk.length);
                ByteBuffer.wrap(chunk).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
                        .get(pcm, size, chunk.length / 2);
                size += chunk.length / 2;
                if (right && !input.isRoutedRight()) {
                    right = false;
                    actual = input.routed();
                }
                listener.onProgress(MicService.peak(chunk), (pcm.length - size + rate - 1) / rate);
            }
            if (size < rate) {
                result.error = "Тест зупинено зарано";
                return result;
            }
            if (!right) result.rerouted = actual == null ? "невідомий" : Mic.describe(context, actual);
            result.pcm = Arrays.copyOf(pcm, size);
            result.report = LevelAnalyzer.analyze(result.pcm, rate);
        } catch (MicInput.MicException e) {
            result.error = cancelled ? "Тест зупинено зарано" : e.getMessage();
        } catch (RuntimeException e) {
            result.error = "Не вдалося відкрити мікрофон";
        }
        return result;
    }
}
