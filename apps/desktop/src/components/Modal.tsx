import { X } from "lucide-react";
import { useEffect, type ReactNode } from "react";

export function Modal({ title, onClose, children, width = 560, footer }: {
  title: ReactNode; onClose: () => void; children: ReactNode; width?: number; footer?: ReactNode;
}) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-6 backdrop-blur-sm fade-in" onMouseDown={onClose}>
      <div className="card modal-card flex max-h-full w-full flex-col" style={{ maxWidth: width }} onMouseDown={(e) => e.stopPropagation()}>
        <div className="flex items-center justify-between border-b hairline px-5 py-4">
          <div className="min-w-0 truncate text-[15px] font-bold">{title}</div>
          <button className="muted hover:text-[var(--text)]" onClick={onClose} aria-label="Kapat"><X size={18} /></button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">{children}</div>
        {footer && <div className="flex justify-end gap-2 border-t hairline px-5 py-3">{footer}</div>}
      </div>
    </div>
  );
}
