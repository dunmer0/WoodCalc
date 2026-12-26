// Salvarea unui fișier făcut în aplicație, în dosarul de descărcări.

/** Numele fără semnele pe care Windows nu le primește în numele de fișiere. */
export const safeFileName = (name: string) => name.replace(/[\\/:*?"<>|]/g, "-");

export function download(name: string, data: BlobPart, type: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([data], { type }));
  a.download = safeFileName(name);
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 2000);
}

export const XLSX_TYPE = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
