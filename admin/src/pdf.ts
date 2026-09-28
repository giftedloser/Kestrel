import * as pdfjs from "pdfjs-dist";
import worker from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import type { Upload } from "./hub";

pdfjs.GlobalWorkerOptions.workerSrc = worker;

/** Turns each page of a PDF into a 1920px-wide PNG, named so the pages play in order. Menus usually arrive as PDFs. */
export async function pdfToImages(file: File): Promise<Upload[]> {
  const doc = await pdfjs.getDocument({ data: new Uint8Array(await file.arrayBuffer()), isEvalSupported: false }).promise;
  const base = file.name.replace(/\.pdf$/i, "").replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^-+|-+$/g, "") || "page";
  const pad = String(doc.numPages).length;
  const out: Upload[] = [];
  for (let n = 1; n <= doc.numPages; n++) {
    const page = await doc.getPage(n);
    const unscaled = page.getViewport({ scale: 1 });
    const viewport = page.getViewport({ scale: 1920 / unscaled.width });
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(viewport.width);
    canvas.height = Math.round(viewport.height);
    const ctx = canvas.getContext("2d")!;
    ctx.fillStyle = "#ffffff"; // PDFs assume a white page
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    await page.render({ canvasContext: ctx, viewport }).promise;
    out.push({ path: `${base}-${String(n).padStart(pad, "0")}.png`, data: canvas.toDataURL("image/png").split(",", 2)[1] });
    page.cleanup();
  }
  await doc.destroy();
  return out;
}
