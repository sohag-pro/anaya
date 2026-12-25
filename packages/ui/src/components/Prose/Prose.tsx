export interface ProseProps {
  /** Plain text. Line breaks are kept; nothing is parsed as markup. */
  children: string;
  /** Sets the text in the monospace font, for code and logs. */
  mono?: boolean;
}

/** A readable block of long plain text: it keeps line breaks, wraps long words and stays selectable. */
export function Prose({ children, mono }: ProseProps) {
  return (
    <div className="a-prose" data-mono={mono || undefined}>
      {children}
    </div>
  );
}

Prose.options = { mono: ['sans', 'mono'] } as const;
