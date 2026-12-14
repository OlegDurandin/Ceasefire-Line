// Stage 6, step 4: the editor's saves keep the file's own formatting. A value
// equal to the one on disk is written back as its original text (`5.0` stays
// `5.0`, an inline `["infantry", "commando"]` stays inline); only what changed
// is printed anew — two-space indent, or on one line where the old container
// was on one line. So a threshold changed in the editor gives the same bytes
// as the same change made by hand (acceptance of step 4).

/** A parsed JSON value with its span in the original text. */
interface Node {
  start: number;
  end: number;
  value: unknown;
  /** Object members (in file order) or array items. */
  members?: Map<string, Node>;
  items?: Node[];
}

function parseNode(text: string): Node {
  let i = 0;
  const ws = () => {
    while (i < text.length && " \t\r\n".includes(text[i]!)) i++;
  };
  const value = (): Node => {
    ws();
    const start = i;
    const c = text[i];
    if (c === "{") {
      i++;
      const members = new Map<string, Node>();
      const obj: Record<string, unknown> = {};
      ws();
      if (text[i] === "}") i++;
      else {
        for (;;) {
          ws();
          const k = value();
          const key = k.value as string;
          ws();
          if (text[i] !== ":") throw new Error(`json: ':' expected at ${i}`);
          i++;
          const v = value();
          members.set(key, v);
          obj[key] = v.value;
          ws();
          if (text[i] === ",") i++;
          else if (text[i] === "}") {
            i++;
            break;
          } else throw new Error(`json: ',' or '}' expected at ${i}`);
        }
      }
      return { start, end: i, value: obj, members };
    }
    if (c === "[") {
      i++;
      const items: Node[] = [];
      ws();
      if (text[i] === "]") i++;
      else {
        for (;;) {
          items.push(value());
          ws();
          if (text[i] === ",") i++;
          else if (text[i] === "]") {
            i++;
            break;
          } else throw new Error(`json: ',' or ']' expected at ${i}`);
        }
      }
      return { start, end: i, value: items.map((n) => n.value), items };
    }
    if (c === '"') {
      i++;
      while (i < text.length && text[i] !== '"') i += text[i] === "\\" ? 2 : 1;
      i++;
    } else {
      while (i < text.length && !",}] \t\r\n".includes(text[i]!)) i++;
    }
    return { start, end: i, value: JSON.parse(text.slice(start, i)) as unknown };
  };
  const root = value();
  ws();
  if (i !== text.length) throw new Error(`json: trailing text at ${i}`);
  return root;
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);

/**
 * One-line JSON in the hand style: `{"a": 1, "b": [1, 2]}`; with `pad` as the
 * old line had it — `{ "a": 1 }`, `[ 1, 2 ]` (stage 6 step 5: Golan-67 events
 * write `{ "kind": "turn", "turn": 3 }`, and an edit reverted gives those bytes back).
 */
function inline(v: unknown, pad: { obj: boolean; arr: boolean } = { obj: false, arr: false }): string {
  const wrap = (open: string, body: string, close: string, on: boolean) => (on && body ? `${open} ${body} ${close}` : `${open}${body}${close}`);
  if (Array.isArray(v)) return wrap("[", v.map((x) => inline(x, pad)).join(", "), "]", pad.arr);
  if (isObj(v)) {
    const e = Object.entries(v).filter(([, x]) => x !== undefined);
    return wrap("{", e.map(([k, x]) => `${JSON.stringify(k)}: ${inline(x, pad)}`).join(", "), "}", pad.obj);
  }
  return JSON.stringify(v);
}

function print(v: unknown, old: Node | undefined, text: string, indent: string): string {
  if (old && same(old.value, v)) return text.slice(old.start, old.end);
  const oldText = old ? text.slice(old.start, old.end) : "";
  const oneLine = old !== undefined && (old.items || old.members) !== undefined && !oldText.includes("\n");
  if (oneLine && (Array.isArray(v) || isObj(v))) return inline(v, { obj: /\{\s/.test(oldText), arr: /\[\s/.test(oldText) });
  const inner = indent + "  ";
  if (Array.isArray(v)) {
    if (!v.length) return "[]";
    const olds = Array.isArray(old?.value) ? old!.items : undefined;
    return `[\n${v.map((x, j) => inner + print(x, olds?.[j], text, inner)).join(",\n")}\n${indent}]`;
  }
  if (isObj(v)) {
    const e = Object.entries(v).filter(([, x]) => x !== undefined);
    if (!e.length) return "{}";
    const olds = isObj(old?.value) ? old!.members : undefined;
    return `{\n${e.map(([k, x]) => `${inner}${JSON.stringify(k)}: ${print(x, olds?.get(k), text, inner)}`).join(",\n")}\n${indent}}`;
  }
  return JSON.stringify(v);
}

/**
 * `value` as a file: unchanged parts as in `original` (the file on disk),
 * changed ones two-space indented; `JSON.stringify(value, null, 2)` when there
 * is no original or it does not parse. Ends with a newline, as the editor's saves.
 */
export function keepFormat(original: string | null, value: unknown): string {
  let root: Node | undefined;
  let text = "";
  if (original !== null) {
    try {
      text = original.replace(/\s+$/, "");
      root = parseNode(text);
    } catch {
      root = undefined;
    }
  }
  if (!root) return JSON.stringify(value, null, 2) + "\n";
  return print(value, root, text, "") + "\n";
}
