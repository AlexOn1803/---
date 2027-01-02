using System;

namespace BtMic
{
    /// <summary>
    /// Вирівнює нерівномірний потік Bluetooth і компенсує різницю годинників
    /// телефону та звукової карти (змінює швидкість щонайбільше на 0,5 %).
    /// </summary>
    public sealed class JitterBuffer
    {
        private readonly object _lock = new object();
        private readonly short[] _ring;
        private readonly int _target, _max;
        private int _read, _count;
        private double _frac, _average;
        private bool _buffering = true;

        public JitterBuffer(int sampleRate, int targetMs)
        {
            _target = sampleRate * targetMs / 1000;
            _max = _target + sampleRate / 5; // +200 мс, далі наздоганяємо стрибком
            _ring = new short[_max + 1];
        }

        public int Count { get { lock (_lock) return _count; } }

        public void Write(byte[] pcm, int offset, int bytes)
        {
            lock (_lock)
            {
                for (int i = 0; i + 1 < bytes; i += 2)
                {
                    if (_count == _max) Skip(_max - _target); // завелика затримка
                    _ring[(_read + _count) % _ring.Length] =
                        (short)(pcm[offset + i] | (pcm[offset + i + 1] << 8));
                    _count++;
                }
            }
        }

        /// <summary>Заповнює блок повністю: звуком або, якщо даних бракує, тишею.</summary>
        public void Read(short[] output, int length)
        {
            lock (_lock)
            {
                if (_buffering)
                {
                    if (_count < _target + length)
                    {
                        Array.Clear(output, 0, length);
                        return;
                    }
                    _buffering = false;
                    _average = _count;
                }

                _average += (_count - _average) * 0.02;
                double error = (_average - _target - length) / _target;
                double step = 1 + Math.Max(-0.005, Math.Min(0.005, error * 0.01));

                for (int i = 0; i < length; i++)
                {
                    if (_count < 2)
                    {
                        Array.Clear(output, i, length - i);
                        _buffering = true;
                        return;
                    }
                    short a = _ring[_read], b = _ring[(_read + 1) % _ring.Length];
                    output[i] = (short)(a + (b - a) * _frac);
                    _frac += step;
                    int whole = (int)_frac;
                    _frac -= whole;
                    Skip(Math.Min(whole, _count));
                }
            }
        }

        private void Skip(int n)
        {
            _read = (_read + n) % _ring.Length;
            _count -= n;
        }
    }
}
