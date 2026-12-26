'use strict';
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('system', {
  openMicSettings: () => ipcRenderer.invoke('open-mic-settings'),
});
