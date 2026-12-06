export interface NativePointerTarget {
  addVirtualLook(dx: number, dy: number): void;
  setVirtualButton(button: number, isDown: boolean): void;
  addWheel(delta: number): void;
}

let activePort: MessagePort | null = null;
let activeInput: NativePointerTarget | null = null;
let installed = false;

function handleBridgeMessage(msg: string): void {
  if (!msg) return;
  const parts = msg.split(",");
  const kind = parts[0];
  if (kind === "g") {
    const fn = (window as unknown as {
      __pbNativeGyro?: (wx: number, wy: number, wz: number, dt: number) => void;
    }).__pbNativeGyro;
    if (fn && parts.length >= 5) {
      fn(Number(parts[1]), Number(parts[2]), Number(parts[3]), Number(parts[4]));
    }
    return;
  }
  if (!activeInput) return;
  if (kind === "m" && parts.length >= 3) {
    activeInput.addVirtualLook(Number(parts[1]), Number(parts[2]));
  } else if (kind === "b" && parts.length >= 3) {
    activeInput.setVirtualButton(Number(parts[1]), parts[2] === "1");
  } else if (kind === "w" && parts.length >= 2) {
    activeInput.addWheel(Number(parts[1]));
  }
}

function attachPort(port: MessagePort): void {
  if (activePort && activePort !== port) {
    try { activePort.onmessage = null; } catch { /* ignore */ }
  }
  activePort = port;
  port.onmessage = (ev: MessageEvent<unknown>) => {
    if (typeof ev.data === "string") handleBridgeMessage(ev.data);
  };
  port.start?.();
}

export function installNativeBridge(): void {
  if (installed || typeof window === "undefined") return;
  installed = true;
  window.addEventListener("message", (e: MessageEvent<unknown>) => {
    if (e.data === "pbmb-pointer" && e.ports && e.ports.length > 0) {
      attachPort(e.ports[0]);
    }
  });
}

export function setNativePointerInput(target: NativePointerTarget | null): void {
  activeInput = target;
}

export function clearNativePointerInput(target: NativePointerTarget): void {
  if (activeInput === target) activeInput = null;
}

export function requestNativePointerLock(lock: boolean): boolean {
  if (!activePort) return false;
  try {
    activePort.postMessage(lock ? "lock" : "unlock");
    return true;
  } catch {
    return false;
  }
}

installNativeBridge();
