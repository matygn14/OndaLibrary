import { useState, useRef, useEffect, type KeyboardEvent } from "react";

export type MenuAction =
  | "import-track"
  | "import-folder"
  | "import-playlist"
  | "show-missing"
  | "show-duplicates"
  | "analyze-library"
  | "analyze-library-force"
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
  action?: MenuAction;
  shortcut?: string;
  divider?: boolean;
  submenu?: MenuItem[];
}

type OpenMenuPath = string[]; // e.g. ["archivo", "importar"]

const archivoMenuItems: MenuItem[] = [
  {
    label: "Importar",
    submenu: [
      { label: "Importar pista", action: "import-track", shortcut: "Ctrl+I" },
      { label: "Importar carpeta", action: "import-folder", shortcut: "Ctrl+Shift+I" },
      { label: "Importar lista de reproducción", action: "import-playlist" },
    ],
  },
  { label: "", divider: true },
  { label: "Mostrar todos los archivos ausentes", action: "show-missing" },
  { label: "Mostrar todos los archivos duplicados", action: "show-duplicates" },
  { label: "", divider: true },
  {
    label: "Biblioteca",
    submenu: [
      { label: "Guardar copia de seguridad", action: "backup-save" },
      { label: "Restaurar biblioteca", action: "backup-restore" },
      { label: "Gestión de copia de seguridad de la biblioteca", action: "backup-manage" },
    ],
  },
  { label: "", divider: true },
  { label: "Exportar colección en formato XML", action: "export-xml" },
  { label: "", divider: true },
  { label: "Preferencias", action: "preferences", shortcut: "Ctrl+," },
  { label: "", divider: true },
  { label: "Abandonar", action: "quit", shortcut: "Alt+F4" },
];

const herramientasMenuItems: MenuItem[] = [
  {
    label: "Analizar",
    submenu: [
      {
        label: "Analizar biblioteca",
        action: "analyze-library",
        shortcut: "Ctrl+A",
      },
      {
        label: "Reanalizar biblioteca",
        action: "analyze-library-force",
      },
    ],
  },
];

function getValidItems(items: MenuItem[]): { item: MenuItem; index: number }[] {
  return items
    .map((item, index) => ({ item, index }))
    .filter(({ item }) => !item.divider);
}

export default function TopMenuBar({ onAction }: TopMenuBarProps) {
  const [openMenuPath, setOpenMenuPath] = useState<OpenMenuPath>([]);
  const [focusedIndex, setFocusedIndex] = useState(-1);
  const menuRef = useRef<HTMLDivElement>(null);

  const isMenuOpen = (path: OpenMenuPath) => {
    if (path.length > openMenuPath.length) return false;
    return path.every((segment, i) => openMenuPath[i] === segment);
  };

  const handleAction = (action: MenuAction) => {
    onAction?.(action);
    setOpenMenuPath([]);
    setFocusedIndex(-1);
  };

  const openSubmenu = (parentPath: OpenMenuPath, index: number) => {
    const newPath = [...parentPath, index.toString()];
    setOpenMenuPath(newPath);
    setFocusedIndex(-1);
  };

  const closeSubmenu = (level: number) => {
    setOpenMenuPath(openMenuPath.slice(0, level));
    setFocusedIndex(-1);
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLElement>, items: MenuItem[], itemIndex: number, currentPath: OpenMenuPath) => {
    const validItems = getValidItems(items);
    const validItem = validItems.find(v => v.index === itemIndex);
    if (!validItem) return;
    const validIndex = validItems.findIndex(v => v.index === itemIndex);
    const isRoot = currentPath.length === 1;

    // validItems is used to compute validIndex and validItem
    void validItems;

    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        if (validIndex < validItems.length - 1) {
          setFocusedIndex(validItems[validIndex + 1]!.index);
        }
        break;
      case "ArrowUp":
        e.preventDefault();
        if (validIndex > 0) {
          setFocusedIndex(validItems[validIndex - 1]!.index);
        }
        break;
      case "ArrowRight":
        e.preventDefault();
        if (validItem.item.submenu) {
          openSubmenu(currentPath, itemIndex);
        } else if (isRoot) {
          // Move to next top-level menu (future: Editar, Ver, etc.)
        }
        break;
      case "ArrowLeft":
        e.preventDefault();
        if (!isRoot) {
          closeSubmenu(currentPath.length - 1);
        }
        break;
      case "Enter":
      case " ":
        e.preventDefault();
        if (validItem.item.action) {
          handleAction(validItem.item.action);
        } else if (validItem.item.submenu) {
          openSubmenu(currentPath, itemIndex);
        }
        break;
      case "Escape":
        if (isRoot) {
          setOpenMenuPath([]);
          setFocusedIndex(-1);
        } else {
          closeSubmenu(currentPath.length - 1);
        }
        break;
    }
  };

  // Close menu when clicking outside
  useEffect(() => {
    const handleClickOutside = (e: globalThis.MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setOpenMenuPath([]);
        setFocusedIndex(-1);
      }
    };
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  const renderMenu = (items: MenuItem[], path: OpenMenuPath, isRoot: boolean) => {
    const isOpen = isMenuOpen(path);

    if (!isOpen) return null;

    return (
      <ul
        className={`top-menu-dropdown ${isRoot ? "" : "top-menu-submenu"}`}
        role="menu"
      >
        {items.map((item, index) => {
          if (item.divider) {
            return <li key={`divider-${path.join("-")}-${index}`} className="top-menu-divider" role="separator" />;
          }
          const itemPath = [...path, index.toString()];
          const isFocused = focusedIndex === index && isMenuOpen(path);
          const hasSubmenu = !!item.submenu;
          const submenuOpen = hasSubmenu && isMenuOpen(itemPath);

          return (
            <li
              key={item.action ?? item.label}
              className="top-menu-row"
              style={hasSubmenu ? { position: "relative" } : undefined}
              onMouseLeave={() => {
                if (hasSubmenu) closeSubmenu(path.length);
              }}
            >
              <div
                role="menuitem"
                tabIndex={isFocused ? 0 : -1}
                className={`top-menu-dropdown-item ${isFocused ? "focused" : ""} ${hasSubmenu ? "has-submenu" : ""}`}
                onClick={() => {
                  if (item.action) handleAction(item.action);
                  else if (item.submenu) openSubmenu(path, index);
                }}
                onMouseEnter={() => {
                  setFocusedIndex(index);
                  if (item.submenu) openSubmenu(path, index);
                }}
                onMouseLeave={() => {
                  if (!item.submenu) setFocusedIndex(-1);
                }}
                onKeyDown={(e) => handleKeyDown(e, items, index, path)}
                aria-haspopup={hasSubmenu}
                aria-expanded={submenuOpen}
              >
                <span className="top-menu-item-label">{item.label}</span>
                {item.shortcut && <span className="top-menu-item-shortcut">{item.shortcut}</span>}
                {hasSubmenu && <span className="top-menu-submenu-arrow">▶</span>}
              </div>
              {item.submenu && renderMenu(item.submenu, itemPath, false)}
            </li>
          );
        })}
      </ul>
    );
  };

  return (
    <nav className="top-menu" ref={menuRef}>
      <div className="top-menu-item-wrapper">
        <button
          className={`top-menu-item ${isMenuOpen(["archivo"]) ? "open" : ""}`}
          onClick={() => setOpenMenuPath(isMenuOpen(["archivo"]) ? [] : ["archivo"])}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              setOpenMenuPath(isMenuOpen(["archivo"]) ? [] : ["archivo"]);
              setFocusedIndex(getValidItems(archivoMenuItems)[0]?.index ?? -1);
            }
          }}
          aria-haspopup="true"
          aria-expanded={isMenuOpen(["archivo"])}
        >
          Archivo
        </button>
        {renderMenu(archivoMenuItems, ["archivo"], true)}
      </div>
      {/* Placeholder for other menu items */}
      <button className="top-menu-item" disabled>Editar</button>
      <button className="top-menu-item" disabled>Ver</button>
      <div className="top-menu-item-wrapper">
        <button
          className={`top-menu-item ${isMenuOpen(["herramientas"]) ? "open" : ""}`}
          onClick={() =>
            setOpenMenuPath(isMenuOpen(["herramientas"]) ? [] : ["herramientas"])
          }
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              setOpenMenuPath(isMenuOpen(["herramientas"]) ? [] : ["herramientas"]);
              setFocusedIndex(getValidItems(herramientasMenuItems)[0]?.index ?? -1);
            }
          }}
          aria-haspopup="true"
          aria-expanded={isMenuOpen(["herramientas"])}
        >
          Herramientas
        </button>
        {renderMenu(herramientasMenuItems, ["herramientas"], true)}
      </div>
      <button className="top-menu-item" disabled>Ayuda</button>
    </nav>
  );
}
