import wasmUrl from "web-ifc/web-ifc.wasm?url";
import { parseIfc } from "./ifc";

export type IfcReply = { progress: [number, number] } | { geo: import("./types").BackdropGeo } | { error: string };
const send = (m: IfcReply, t: Transferable[] = []) => (self as unknown as Worker).postMessage(m, t);

self.onmessage = async (e: MessageEvent<ArrayBuffer>) => {
  try {
    const geo = await parseIfc(new Uint8Array(e.data), wasmUrl, (a, b) => send({ progress: [a, b] }));
    send({ geo }, [geo.pos.buffer, geo.seg.buffer, geo.tri.buffer]);
  } catch (err) {
    send({ error: err instanceof Error ? err.message : String(err) });
  }
};
