'use strict';
const { app, BrowserWindow, ipcMain, session, shell, systemPreferences } = require('electron');
const path = require('node:path');

app.setAppUserModelId('com.mictester.pc');

function createWindow() {
  const win = new BrowserWindow({
    width: 920,
    height: 760,
    minWidth: 420,
    minHeight: 520,
    backgroundColor: '#12171c',
    autoHideMenuBar: true,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      spellcheck: false, // інакше Chromium завантажує словники з інтернету
      backgroundThrottling: false, // тест не має сповільнюватися, коли вікно згорнуто
    },
  });
  win.removeMenu();
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.on('will-navigate', (e) => e.preventDefault());
  win.loadFile(path.join(__dirname, 'index.html'));
}

app.whenReady().then(async () => {
  // Дозволяємо лише звук; камера та решта можливостей закриті.
  session.defaultSession.setPermissionRequestHandler((wc, permission, done, details) => {
    done(permission === 'media' && !(details.mediaTypes || []).includes('video'));
  });
  session.defaultSession.setPermissionCheckHandler((wc, permission, origin, details) =>
    permission === 'media' && details.mediaType !== 'video');

  ipcMain.handle('open-mic-settings', () => {
    if (process.platform === 'win32') return shell.openExternal('ms-settings:privacy-microphone');
    if (process.platform === 'darwin') {
      return shell.openExternal('x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone');
    }
    return undefined;
  });

  if (process.platform === 'darwin') await systemPreferences.askForMediaAccess('microphone');
  createWindow();
});

app.on('window-all-closed', () => app.quit());
