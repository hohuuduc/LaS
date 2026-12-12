'use strict';

const { app, BrowserWindow, dialog, Menu } = require('electron');
const { spawn } = require('node:child_process');
const { mkdirSync } = require('node:fs');
const path = require('node:path');

const startupTimeout = 30_000;
const logLimit = 8_192;
const readyLine = /^LAS_DESKTOP_READY (http:\/\/127\.0\.0\.1:([1-9]\d{0,4}))$/;
const portableRoot = app.isPackaged
  ? path.dirname(process.execPath)
  : path.resolve(__dirname, '..', 'dist', 'LaS-Portable');
const userData = path.join(portableRoot, 'data', 'desktop');
const iconPath = path.join(app.isPackaged ? portableRoot : path.resolve(__dirname, '..'), 'assets', 'las.ico');

let mainWindow;
let backend;
let stopping = false;
let mayQuit = false;

function showFailure(message, detail) {
  dialog.showMessageBoxSync({
    type: 'error',
    title: 'LaS',
    message,
    detail,
    buttons: ['Đóng'],
    noLink: true,
  });
}

function startBackend() {
  const executable = path.join(portableRoot, 'LaS.exe');
  const child = spawn(executable, ['--desktop'], {
    cwd: portableRoot,
    windowsHide: true,
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  const instance = { child, stderr: '', closed: false, ready: false };
  backend = instance;
  child.stdin.on('error', () => {
    // If the child has already closed its stdin, its close event completes shutdown.
  });
  child.stderr.setEncoding('utf8');
  child.stderr.on('data', chunk => {
    instance.stderr = (instance.stderr + chunk).slice(-logLimit);
  });
  instance.finished = new Promise(resolve => {
    child.once('close', (code, signal) => {
      instance.closed = true;
      resolve();
      if (instance.ready && !stopping) {
        const detail = instance.stderr.trim() || 'Mã thoát ' + (code ?? signal ?? 'không rõ') + '.';
        showFailure('Tiến trình ghi âm LaS đã dừng.', detail);
        app.quit();
      }
    });
  });
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      reject(new Error('LaS.exe chưa báo sẵn sàng sau 30 giây.'));
    }, startupTimeout);
    let tail = '';
    child.stdout.setEncoding('utf8');
    child.stdout.on('data', chunk => {
      if (instance.ready) return;
      const lines = (tail + chunk).split('\n');
      tail = lines.pop().slice(-logLimit);
      for (const line of lines) {
        const match = readyLine.exec(line.replace(/\r$/, ''));
        if (match && Number(match[2]) <= 65535) {
          instance.ready = true;
          clearTimeout(timer);
          resolve(match[1]);
          break;
        }
      }
    });
    child.once('error', error => {
      clearTimeout(timer);
      if (error.code === 'ENOENT') {
        reject(new Error('Không tìm thấy LaS.exe trong thư mục ' + portableRoot + '.'));
      } else {
        reject(new Error('Không thể chạy LaS.exe. ' + error.message));
      }
    });
    instance.finished.then(() => {
      clearTimeout(timer);
      reject(new Error('LaS.exe đã dừng trước khi sẵn sàng.'));
    });
  });
}

async function openWindow(origin) {
  const window = new BrowserWindow({
    title: 'LaS',
    icon: iconPath,
    width: 1220,
    height: 840,
    minWidth: 560,
    minHeight: 440,
    show: false,
    backgroundColor: '#ffffff',
    webPreferences: {
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
    },
  });
  mainWindow = window;
  window.on('close', event => {
    if (!mayQuit) {
      event.preventDefault();
      queueMicrotask(() => app.quit());
    }
  });
  window.on('closed', () => { mainWindow = undefined; });
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  function guardNavigation(event) {
    const url = URL.parse(event.url);
    if (!url || url.origin !== origin || url.protocol !== 'http:') event.preventDefault();
  }
  window.webContents.on('will-frame-navigate', guardNavigation);
  window.webContents.on('will-redirect', guardNavigation);
  window.webContents.session.setPermissionRequestHandler((_contents, _permission, callback) => callback(false));
  window.webContents.session.setPermissionCheckHandler(() => false);
  await window.loadURL(origin);
  if (!stopping) window.show();
}

function configure() {
  mkdirSync(userData, { recursive: true });
  app.setPath('userData', userData);
  return app.requestSingleInstanceLock();
}

app.setName('LaS Desktop');
let configured;
try {
  configured = configure();
} catch (error) {
  app.whenReady().then(() => {
    showFailure('Không thể mở LaS Desktop.', 'Không thể tạo thư mục dữ liệu. ' + error.message);
    app.quit();
  });
}

if (configured === false) app.quit();
if (configured) {
  app.on('second-instance', () => {
    if (!mainWindow || stopping) return;
    if (mainWindow.isMinimized()) mainWindow.restore();
    mainWindow.show();
    mainWindow.focus();
  });
  app.on('before-quit', event => {
    if (mayQuit || !backend || backend.closed) {
      mayQuit = true;
      return;
    }
    event.preventDefault();
    if (stopping) return;
    stopping = true;
    if (mainWindow && !mainWindow.isDestroyed()) mainWindow.setTitle('LaS · Đang kết thúc…');
    backend.child.stdin.end();
    backend.finished.then(() => {
      mayQuit = true;
      app.quit();
    });
  });
  app.whenReady().then(async () => {
    Menu.setApplicationMenu(null);
    try {
      const origin = await startBackend();
      if (!stopping && !backend.closed) await openWindow(origin);
    } catch (error) {
      if (!stopping) {
        const detail = [error.message, backend?.stderr.trim()].filter(Boolean).join('\n\n');
        showFailure('Không thể mở LaS Desktop.', detail);
        app.quit();
      }
    }
  });
}
