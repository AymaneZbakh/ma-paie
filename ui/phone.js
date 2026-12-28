// iPhone (ou iPad, qui se présente comme un Mac) : même interface, adaptée au doigt.
export const phone = /iPhone|iPad/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);
document.documentElement.classList.toggle("phone", phone);
