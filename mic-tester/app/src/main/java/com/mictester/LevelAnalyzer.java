package com.mictester;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** Рахує рівні звуку й робить висновок. Не залежить від Android. */
final class LevelAnalyzer {
    enum Verdict { OK, SILENT, QUIET, NO_SPEECH, CLIPPING }

    static final double FLOOR_DB = -96;
    /** Тихіше за це навіть найгучніший фрагмент – голос майже не чути. */
    static final double QUIET_DB = -50;
    /** Мінімальна різниця між голосом і тишею. */
    static final double SPEECH_RANGE_DB = 10;
    private static final int CLIP_LEVEL = 32700;
    private static final double CLIP_SHARE = 0.001;

    static final class Report {
        final Verdict verdict;
        final double loudDb;
        final double floorDb;

        Report(Verdict verdict, double loudDb, double floorDb) {
            this.verdict = verdict;
            this.loudDb = loudDb;
            this.floorDb = floorDb;
        }
    }

    private LevelAnalyzer() {}

    static double rmsDb(short[] pcm, int from, int to) {
        if (to <= from) return FLOOR_DB;
        double mean = 0;
        for (int i = from; i < to; i++) mean += pcm[i];
        mean /= to - from;
        double sum = 0;
        for (int i = from; i < to; i++) {
            double v = pcm[i] - mean; // прибираємо постійне зміщення, щоб воно не здавалося звуком
            sum += v * v;
        }
        double rms = Math.sqrt(sum / (to - from)) / 32768;
        return rms <= 0 ? FLOOR_DB : Math.max(FLOOR_DB, 20 * Math.log10(rms));
    }

    static Report analyze(short[] pcm, int sampleRate) {
        int window = Math.max(1, sampleRate / 10);
        int start = pcm.length > window * 6 ? window * 3 : 0; // клацання під час увімкнення
        List<Double> levels = new ArrayList<>();
        for (int i = start; i + window <= pcm.length; i += window) {
            levels.add(rmsDb(pcm, i, i + window));
        }
        if (levels.isEmpty()) return new Report(Verdict.SILENT, FLOOR_DB, FLOOR_DB);
        Collections.sort(levels);
        double floor = levels.get(levels.size() / 10);
        double loud = levels.get((levels.size() - 1) * 9 / 10);

        int clipped = 0;
        for (int i = start; i < pcm.length; i++) {
            if (Math.abs((int) pcm[i]) >= CLIP_LEVEL) clipped++;
        }

        Verdict verdict;
        if (levels.get(levels.size() - 1) <= FLOOR_DB) verdict = Verdict.SILENT;
        else if (clipped > (pcm.length - start) * CLIP_SHARE) verdict = Verdict.CLIPPING;
        else if (loud < QUIET_DB) verdict = Verdict.QUIET;
        else if (loud - floor < SPEECH_RANGE_DB) verdict = Verdict.NO_SPEECH;
        else verdict = Verdict.OK;
        return new Report(verdict, loud, floor);
    }
}
