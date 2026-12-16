export default function Library() {
  return (
    <section className="library">
      <div className="library-toolbar">
        <input
          className="library-search"
          type="search"
          placeholder="Buscar…"
          aria-label="Buscar"
        />
        <button className="library-btn">Importar carpeta…</button>
      </div>

      <div className="library-table">
        <div className="library-header">
          <span>Título</span>
          <span>Artista</span>
          <span>Álbum</span>
          <span>BPM</span>
          <span>Key</span>
          <span>Duración</span>
        </div>
        <div className="library-empty">
          La biblioteca está vacía. Importá una carpeta para empezar.
        </div>
      </div>
    </section>
  );
}
