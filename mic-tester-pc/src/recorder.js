'use strict';
/* Записує звук рівно з одного вибраного мікрофона. */
(function (root) {
  const OPEN_TIMEOUT_MS = 12000; // Bluetooth-гарнітура перемикається в режим розмови кілька секунд
  const WARMUP_MS = 4000; // поки канал Bluetooth вмикається, система віддає самі нулі
  const STALL_MS = 3000;

  const WORKLET = `registerProcessor('tap', class extends AudioWorkletProcessor {
    process(inputs) {
      const ch = inputs[0][0];
      if (ch) this.port.postMessage(ch.slice());
      return true;
    }
  });`;

  const stopStream = (stream) => stream.getTracks().forEach((t) => t.stop());

  /** Повертає {status, pcm, sampleRate, deviceRate, report}. */
  async function record(deviceId, seconds, { signal, onLevel }) {
    let stream;
    let ctx;
    let url;
    try {
      stream = await open(deviceId, signal);
      const [track] = stream.getAudioTracks();
      const settings = track.getSettings();
      if (settings.deviceId !== deviceId) return { status: 'rerouted' };

      ctx = new AudioContext();
      url = URL.createObjectURL(new Blob([WORKLET], { type: 'text/javascript' }));
      await ctx.audioWorklet.addModule(url);
      await ctx.resume();
      const source = ctx.createMediaStreamSource(stream);
      const tap = new AudioWorkletNode(ctx, 'tap', { channelCount: 1, channelCountMode: 'explicit' });
      const mute = ctx.createGain();
      mute.gain.value = 0; // не відтворюємо мікрофон у динаміки: був би свист
      source.connect(tap).connect(mute).connect(ctx.destination);

      const got = await collect(tap.port, track, ctx.sampleRate, seconds, signal, onLevel);
      if (got.lost) return { status: 'lost' };
      if (got.pcm.length < ctx.sampleRate) return { status: signal.aborted ? 'cancelled' : 'openFailed' };
      return {
        status: 'done',
        pcm: got.pcm,
        sampleRate: ctx.sampleRate,
        deviceRate: settings.sampleRate || ctx.sampleRate,
        report: root.Analyzer.analyze(got.pcm, ctx.sampleRate),
      };
    } catch (e) {
      if (signal.aborted) return { status: 'cancelled' };
      if (e.name === 'NotAllowedError') return { status: 'denied' };
      if (e.name === 'NotFoundError' || e.name === 'OverconstrainedError') return { status: 'lost' };
      return { status: 'openFailed' };
    } finally {
      if (stream) stopStream(stream);
      if (ctx) await ctx.close();
      if (url) URL.revokeObjectURL(url);
    }
  }

  function open(deviceId, signal) {
    return new Promise((resolve, reject) => {
      let settled = false;
      const fail = (e) => { settled = true; clearTimeout(timer); reject(e); };
      const timer = setTimeout(() => fail(new Error('timeout')), OPEN_TIMEOUT_MS);
      signal.addEventListener('abort', () => fail(new Error('aborted')), { once: true });
      navigator.mediaDevices.getUserMedia({
        audio: {
          deviceId: { exact: deviceId },
          // Обробка приховала б справжній шум і гучність мікрофона.
          echoCancellation: false,
          noiseSuppression: false,
          autoGainControl: false,
        },
      }).then((stream) => {
        if (settled) return stopStream(stream); // відкрився запізно
        clearTimeout(timer);
        settled = true;
        return resolve(stream);
      }, fail);
    });
  }

  function collect(port, track, rate, seconds, signal, onLevel) {
    return new Promise((resolve) => {
      const pcm = new Float32Array(rate * seconds);
      const step = Math.floor(rate / 20);
      const started = performance.now();
      let size = 0;
      let shown = 0;
      let live = false;
      let last = started;

      const finish = (lost) => {
        clearInterval(watchdog);
        port.onmessage = null;
        resolve({ pcm: pcm.slice(0, size), lost });
      };
      const watchdog = setInterval(() => {
        if (performance.now() - last > STALL_MS) finish(false);
      }, 500);
      track.addEventListener('ended', () => finish(true), { once: true });
      signal.addEventListener('abort', () => finish(false), { once: true });
      if (signal.aborted) finish(false);

      port.onmessage = ({ data }) => {
        last = performance.now();
        if (!live) {
          live = data.some((v) => v !== 0) || last - started > WARMUP_MS;
          if (!live) return;
        }
        const part = data.subarray(0, pcm.length - size);
        pcm.set(part, size);
        size += part.length;
        if (size - shown >= step) {
          onLevel(root.Analyzer.rmsDb(pcm, shown, size), Math.ceil((pcm.length - size) / rate));
          shown = size;
        }
        if (size >= pcm.length) finish(false);
      };
    });
  }

  root.Recorder = { record };
})(self);
