const MENU_ITEMS = ["Opción 1", "Opción 2", "Opción 3", "Opción 4", "Opción 5"];

interface TopMenuBarProps {
  onItem?: (index: number) => void;
}

export default function TopMenuBar({ onItem }: TopMenuBarProps) {
  return (
    <nav className="top-menu">
      {MENU_ITEMS.map((label, i) => (
        <button
          key={label}
          className="top-menu-item"
          onClick={() => onItem?.(i)}
        >
          {label}
        </button>
      ))}
    </nav>
  );
}
