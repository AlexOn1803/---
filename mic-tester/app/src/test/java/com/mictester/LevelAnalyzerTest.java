package com.mictester;

import static org.junit.Assert.assertEquals;

import com.mictester.LevelAnalyzer.Verdict;

import org.junit.Test;

import java.util.Random;

public class LevelAnalyzerTest {
    private static final int RATE = 16000;

    /** Дві секунди тиші, дві секунди тону; шум присутній завжди. */
    private static short[] signal(double tone, double noise, int offset) {
        Random random = new Random(1);
        short[] pcm = new short[RATE * 4];
        for (int i = 0; i < pcm.length; i++) {
            double v = offset + noise * random.nextGaussian();
            if (i > pcm.length / 2) v += tone * Math.sin(2 * Math.PI * 300 * i / RATE);
            pcm[i] = (short) Math.max(-32768, Math.min(32767, v));
        }
        return pcm;
    }

    private static Verdict verdict(short[] pcm) {
        return LevelAnalyzer.analyze(pcm, RATE).verdict;
    }

    @Test public void speechIsOk() { assertEquals(Verdict.OK, verdict(signal(6000, 20, 0))); }
    @Test public void zerosAreSilent() { assertEquals(Verdict.SILENT, verdict(new short[RATE * 4])); }
    @Test public void emptyIsSilent() { assertEquals(Verdict.SILENT, verdict(new short[0])); }
    @Test public void constantOffsetIsSilent() { assertEquals(Verdict.SILENT, verdict(signal(0, 0, 900))); }
    @Test public void faintIsQuiet() { assertEquals(Verdict.QUIET, verdict(signal(40, 5, 0))); }
    @Test public void steadyNoiseIsNotSpeech() { assertEquals(Verdict.NO_SPEECH, verdict(signal(0, 800, 0))); }
    @Test public void overloadIsClipping() { assertEquals(Verdict.CLIPPING, verdict(signal(60000, 20, 0))); }

    @Test public void fullScaleSineIsMinus3Db() {
        short[] pcm = new short[RATE];
        for (int i = 0; i < RATE; i++) pcm[i] = (short) (32767 * Math.sin(2 * Math.PI * 100 * i / RATE));
        assertEquals(-3.0, LevelAnalyzer.rmsDb(pcm, 0, RATE), 0.1);
    }
}
