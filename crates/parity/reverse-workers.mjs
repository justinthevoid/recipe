// Browser worker interface for the parity runner. Test the packaged worker
// through a real module transfer, structured clones and transferable replies.
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";

if (!isMainThread) {
  globalThis.self = { postMessage: (...args) => parentPort.postMessage(...args) };
  await import(workerData);
  parentPort.on("message", data => self.onmessage({ data }));
}

export class BrowserWorker {
  static count = 0;
  constructor(url) {
    BrowserWorker.count++;
    this.worker = new Worker(new URL(import.meta.url), { workerData: url.href });
    this.worker.on("message", data => this.onmessage({ data }));
    this.worker.on("error", error => this.onerror(error));
  }
  postMessage(request) { this.worker.postMessage(request); }
  terminate() { return this.worker.terminate(); }
}
