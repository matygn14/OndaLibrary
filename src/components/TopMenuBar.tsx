import { useState, useRef, useEffect, type KeyboardEvent } from "react";

export type MenuAction =
  | "import-track"
  | "import-folder"
  | "import-playlist"
  | "show-missing"
  | "show-duplicates"
  | "backup-save"
  | "backup-restore"
  | "backup-manage"
  | "export-xml"
  | "preferences"
  | "quit";

interface TopMenuBarProps {
  onAction?: (action: MenuAction) => void;
}

interface MenuItem {
  label: string;
  action: MenuAction;
  shortcut?: string;
  divider?: boolean;
}

const archivoMenuItems: MenuItem[] = [
  { label: "Importar pista", action: "import-track", shortcut: "Ctrl+I" },
  { label: "Importar carpeta", action: "import-folder", shortcut: "Ctrl+Shift+I" },
  { label: "Importar lista de reproducción", action: "import-playlist" },
  { label: "", action: "import-track", divider: true }, // divider
  { label: "Mostrar todos los archivos ausentes", action: "show-missing" },
  { label: "Mostrar todos los archivos duplicados", action: "show-duplicates" },
  { label: "", action: "import-track", divider: true },
  { label: "Guardar copia de seguridad", action: "backup-save" },
  { label: "Restaurar biblioteca", action: "backup-restore" },
  { label: "Gestión de copia de seguridad de la biblioteca", action: "backup-manage" },
  { label: "", action: "import-track", divider: true },
  { label: "Exportar colección en formato XML", action: "export-xml" },
  { label: "", action: "import-track", divider: true },
  { label: "Preferencias", action: "preferences", shortcut: "Ctrl+," },
  { label: "", action: "import-track", divider: true },
  { label: "Abandonar", action: "quit", shortcut: "Alt+F4" },
];

export default function TopMenuBar({ onAction }: TopMenuBarProps) {
  const [openMenu, setOpenMenu] = useState<string | null>(null);
  const [focusedIndex, setFocusedIndex] = useState(-1);
  const menuRef = useRef<HTMLDivElement>(null);

  // Get valid (non-divider) items and their original indices
  const getValidItems = () => {
    return archivoMenuItems
      .map((item, index) => ({ item, index }))
      .filter(({ item }) => !item.divider);
  };

  const handleAction = (action: MenuAction) => {
    onAction?.(action);
    setOpenMenu(null);
    setFocusedIndex(-1);
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLElement>, itemIndex: number) => {
    const validItems = getValidItems();
    const validItem = validItems.find(v => v.index === itemIndex);
    if (!validItem) return;
    const validIndex = validItems.findIndex(v => v.index === itemIndex);

    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        if (validIndex < validItems.length - 1) {
          setFocusedIndex(validItems[validIndex + 1].index);
        }
        break;
      case "ArrowUp":
        e.preventDefault();
        if (validIndex > 0) {
          setFocusedIndex(validItems[validIndex - 1].index);
        }
        break;
      case "Enter":
      case " ":
        e.preventDefault();
        handleAction(validItem.item.action);
        break;
      case "Escape":
        setOpenMenu(null);
        setFocusedIndex(-1);
        break;
    }
  };

  // Close menu when clicking outside
  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setOpenMenu(null);
        setFocusedIndex(-1);
      }
    };
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  return (
    <nav className="top-menu" ref={menuRef}>
      <div className="top-menu-item-wrapper">
        <button
          className={`top-menu-item ${openMenu === "archivo" ? "open" : ""}`}
          onClick={() => setOpenMenu(openMenu === "archivo" ? null : "archivo")}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              setOpenMenu(openMenu === "archivo" ? null : "archivo");
              setFocusedIndex(getValidItems()[0]?.index ?? -1);
            }
          }}
          aria-haspopup="true"
          aria-expanded={openMenu === "archivo"}
        >
          Archivo
        </button>
        {openMenu === "archivo" && (
          <ul className="top-menu-dropdown" role="menu">
            {archivoMenuItems.map((item, index) => {
              if (item.divider) {
                return <li key={`divider-${index}`} className="top-menu-divider" role="separator" />;
              }
              const isFocused = focusedIndex === index;
              return (
                <li
                  key={item.action}
                  role="menuitem"
                  tabIndex={isFocused ? 0 : -1}
                  className={`top-menu-dropdown-item ${isFocused ? "focused" : ""}`}
                  onClick={() => handleAction(item.action)}
                  onMouseEnter={() => setFocusedIndex(index)}
                  onKeyDown={(e) => handleKeyDown(e, index)}
                >
                  <span className="top-menu-item-label">{item.label}</span>
                  {item.shortcut && <span className="top-menu-item-shortcut">{item.shortcut}</span>}
                </li>
              );
            })}
          </ul>
        )}
      </div>
      {/* Placeholder for other menu items */}
      <button className="top-menu-item" disabled>Editar</button>
      <button className="top-menu-item" disabled>Ver</button>
      <button className="top-menu-item" disabled>Herramientas</button>
      <button className="top-menu-item" disabled>Ayuda</button>
    </nav>
  );
}