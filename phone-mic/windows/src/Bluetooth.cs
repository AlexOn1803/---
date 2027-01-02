using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;

namespace BtMic
{
    public sealed class BluetoothDevice
    {
        public ulong Address;
        public string Name;
        public bool IsPhone;
        public override string ToString() { return Name; }
    }

    public static class Bluetooth
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct SearchParams
        {
            public int Size;
            public int ReturnAuthenticated, ReturnRemembered, ReturnUnknown, ReturnConnected, IssueInquiry;
            public byte TimeoutMultiplier;
            public IntPtr Radio;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct SystemTime
        {
            public short Year, Month, DayOfWeek, Day, Hour, Minute, Second, Milliseconds;
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct DeviceInfo
        {
            public int Size;
            public ulong Address;
            public uint ClassOfDevice;
            public int Connected, Remembered, Authenticated;
            public SystemTime LastSeen, LastUsed;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 248)] public string Name;
        }

        [DllImport("BluetoothApis.dll", SetLastError = true)]
        private static extern IntPtr BluetoothFindFirstDevice(ref SearchParams search, ref DeviceInfo info);

        [DllImport("BluetoothApis.dll", SetLastError = true)]
        private static extern bool BluetoothFindNextDevice(IntPtr find, ref DeviceInfo info);

        [DllImport("BluetoothApis.dll", SetLastError = true)]
        private static extern bool BluetoothFindDeviceClose(IntPtr find);

        /// <summary>Пристрої, з якими у Windows уже створено пару. Телефони йдуть першими.</summary>
        public static List<BluetoothDevice> PairedDevices()
        {
            var result = new List<BluetoothDevice>();
            var search = new SearchParams { ReturnAuthenticated = 1 };
            search.Size = Marshal.SizeOf(typeof(SearchParams));
            var info = new DeviceInfo { Size = Marshal.SizeOf(typeof(DeviceInfo)) };

            IntPtr find = BluetoothFindFirstDevice(ref search, ref info);
            if (find == IntPtr.Zero) return result;
            try
            {
                do
                {
                    result.Add(new BluetoothDevice
                    {
                        Address = info.Address,
                        Name = string.IsNullOrEmpty(info.Name) ? info.Address.ToString("X12") : info.Name,
                        IsPhone = ((info.ClassOfDevice >> 8) & 0x1F) == 2
                    });
                    info = new DeviceInfo { Size = info.Size };
                } while (BluetoothFindNextDevice(find, ref info));
            }
            finally
            {
                BluetoothFindDeviceClose(find);
            }
            return result.OrderByDescending(d => d.IsPhone).ThenBy(d => d.Name).ToList();
        }
    }

    /// <summary>RFCOMM-з'єднання з телефоном через Winsock.</summary>
    public sealed class BluetoothTransport : ITransport
    {
        /// <summary>Той самий UUID прописаний у MicService.java.</summary>
        private static readonly Guid Service = new Guid("7d2f1c5e-3a4b-4c8d-9e60-b7a1c0d2e3f4");

        private const AddressFamily AfBluetooth = (AddressFamily)32;
        private const ProtocolType Rfcomm = (ProtocolType)3;

        private readonly ulong _address;
        private readonly object _lock = new object();
        private Socket _socket;

        public BluetoothTransport(ulong address) { _address = address; }

        public Stream Connect()
        {
            Socket socket;
            try
            {
                socket = new Socket(AfBluetooth, SocketType.Stream, Rfcomm);
            }
            catch (SocketException)
            {
                throw new IOException("На ПК вимкнено Bluetooth або немає адаптера");
            }
            lock (_lock) _socket = socket;
            try
            {
                // порт 0 + UUID: Windows сама знаходить канал сервісу на телефоні
                socket.Connect(new BluetoothEndPoint(_address, Service));
                return new TimeoutStream(socket);
            }
            catch (SocketException e)
            {
                socket.Close();
                throw new IOException("Телефон не відповідає. Увімкни мікрофон у програмі на телефоні (код "
                                      + e.ErrorCode + ")");
            }
        }

        public void Abort()
        {
            lock (_lock) if (_socket != null) _socket.Close();
        }

        private sealed class TimeoutStream : NetworkStream
        {
            private readonly Socket _s;
            public TimeoutStream(Socket s) : base(s, true) { _s = s; }

            public override int Read(byte[] buffer, int offset, int size)
            {
                // телефон шле дані безперервно, навіть коли мікрофон приглушено
                if (!_s.Poll(5000000, SelectMode.SelectRead))
                    throw new IOException("Зв'язок із телефоном втрачено");
                return base.Read(buffer, offset, size);
            }
        }

        /// <summary>SOCKADDR_BTH: family u16, адреса u64, GUID сервісу, порт u32 (без вирівнювання).</summary>
        private sealed class BluetoothEndPoint : EndPoint
        {
            private readonly ulong _address;
            private readonly Guid _service;

            public BluetoothEndPoint(ulong address, Guid service)
            {
                _address = address;
                _service = service;
            }

            public override AddressFamily AddressFamily { get { return AfBluetooth; } }

            public override SocketAddress Serialize()
            {
                var sa = new SocketAddress(AfBluetooth, 30);
                byte[] address = BitConverter.GetBytes(_address);
                byte[] service = _service.ToByteArray();
                for (int i = 0; i < 8; i++) sa[2 + i] = address[i];
                for (int i = 0; i < 16; i++) sa[10 + i] = service[i];
                for (int i = 26; i < 30; i++) sa[i] = 0;
                return sa;
            }

            public override EndPoint Create(SocketAddress socketAddress) { return this; }
        }
    }
}
