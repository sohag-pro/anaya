/** Gallery only: an empty box that holds an open palette in place of the page. */
export function CommandPalettePreviewBox({ boxRef }: { boxRef: (el: HTMLDivElement | null) => void }) {
  return <div ref={boxRef} className="a-command-palette-preview" />;
}
