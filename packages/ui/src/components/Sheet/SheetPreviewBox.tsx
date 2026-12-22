/** Gallery only: an empty box that holds an open sheet in place of the page. */
export function SheetPreviewBox({ boxRef }: { boxRef: (el: HTMLDivElement | null) => void }) {
  return <div ref={boxRef} className="a-sheet-preview" />;
}
