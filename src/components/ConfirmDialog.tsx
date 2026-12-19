import { useEffect, useRef, useState } from "react";

/**
 * Small centered confirmation dialog for the "Quitar de la colección" flow.
 *
 * Both buttons proceed with the removal from the collection; they only
 * differ in whether the file on disk is deleted too:
 *   - confirmLabel ("Sí")  → onConfirm(true, remember)
 *   - cancelLabel  ("No")  → onConfirm(false, remember)
 *
 * The optional checkbox ("No volver a preguntar") lets the caller persist
 * the answer so the next removal applies the remembered choice without
 * asking again. Dismissing the dialog (Escape / backdrop click) cancels
 * everything: nothing is removed and nothing is remembered.
 */
export default function ConfirmDialog({
  title,
  body,
  confirmLabel = "Sí",
  cancelLabel = "No",
  rememberLabel,
  initialRemember = false,
  onConfirm,
  onCancel,
}: {
  title: string;
  body: string;
  confirmLabel?: string;
  cancelLabel?: string;
  /** When set, renders the "don't ask again" checkbox. */
  rememberLabel?: string;
  initialRemember?: boolean;
  /** `confirm` is which answer button was pressed (true = confirmLabel). */
  onConfirm: (confirm: boolean, remember: boolean) => void;
  onCancel: () => void;
}) {
  const [remember, setRemember] = useState(initialRemember);
  const confirmRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    confirmRef.current?.focus();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);

  return (
    <div
      className="dialog-overlay"
      onMouseDown={(e) => {
        // Only dismiss when the backdrop itself is clicked
        if (e.target === e.currentTarget) onCancel();
      }}
    >
      <div className="dialog" role="dialog" aria-modal="true" aria-label={title}>
        <div className="dialog-title">{title}</div>
        <div className="dialog-body">{body}</div>
        {rememberLabel != null && (
          <label className="dialog-remember">
            <input
              type="checkbox"
              checked={remember}
              onChange={(e) => setRemember(e.target.checked)}
            />
            <span>{rememberLabel}</span>
          </label>
        )}
        <div className="dialog-actions">
          <button
            ref={confirmRef}
            type="button"
            className="dialog-btn dialog-btn--primary"
            onClick={() => onConfirm(true, remember)}
          >
            {confirmLabel}
          </button>
          <button
            type="button"
            className="dialog-btn"
            onClick={() => onConfirm(false, remember)}
          >
            {cancelLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
