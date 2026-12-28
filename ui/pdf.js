// Lit la première page d'un roster PDF Jeppesen : liste des mots et de leur position.
export async function readPdf(file) {
  const { pdfjsLib } = window;
  pdfjsLib.GlobalWorkerOptions.workerSrc = "/vendor/pdf.worker.min.js";
  const doc = await pdfjsLib.getDocument({ data: new Uint8Array(await file.arrayBuffer()), isEvalSupported: false }).promise;
  try {
    const content = await (await doc.getPage(1)).getTextContent();
    return content.items.map((w) => ({ word: w.str, x: w.transform[4], y: w.transform[5] }));
  } finally { doc.destroy(); }
}
