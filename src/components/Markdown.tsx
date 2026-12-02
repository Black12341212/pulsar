import { memo, useMemo } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { api } from "../lib/api";
import { useStore } from "../lib/store";

// Hash links survive react-markdown URL sanitization; "citation:" would be stripped.
function linkCitations(source: string): string {
  const parts = source.split(/(```[\s\S]*?```)/g);
  return parts
    .map((part) => {
      if (part.startsWith("```")) return part;
      const inline = part.split(/(`[^`]*`)/g);
      return inline
        .map((chunk) => {
          if (chunk.startsWith("`")) return chunk;
          return chunk.replace(/\[(\d{1,2}(?:\s*,\s*\d{1,2})*)\]/g, (_m, group: string) =>
            group
              .split(/\s*,\s*/)
              .map((n) => `[${n}](#cite-${n})`)
              .join(""),
          );
        })
        .join("");
    })
    .join("");
}

function MarkdownInner({ content }: { content: string }) {
  const setSourcesOpen = useStore((s) => s.setSourcesOpen);
  const linked = useMemo(() => linkCitations(content), [content]);

  const openCitation = (n: number) => {
    setSourcesOpen(true);
    window.setTimeout(() => {
      window.dispatchEvent(new CustomEvent("pulsar:cite", { detail: n }));
    }, 80);
  };

  const components: Components = {
    a({ href, children, node: _node, ...props }) {
      if (href?.startsWith("#cite-")) {
        const n = Number(href.slice("#cite-".length));
        return (
          <sup className="citation">
            <button
              type="button"
              onClick={() => openCitation(n)}
              title={`Источник ${n}`}
              aria-label={`Открыть источник ${n}`}
            >
              [{n}]
            </button>
          </sup>
        );
      }
      return (
        <a
          href={href}
          {...props}
          onClick={(e) => {
            e.preventDefault();
            if (href) api.openUrl(href).catch(() => {});
          }}
        >
          {children}
        </a>
      );
    },
    pre({ children }) {
      return <pre className="code-block">{children}</pre>;
    },
    table({ children }) {
      return (
        <div className="table-wrap">
          <table>{children}</table>
        </div>
      );
    },
  };

  return (
    <div className="markdown">
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
        {linked}
      </ReactMarkdown>
    </div>
  );
}

export const Markdown = memo(MarkdownInner);
