import init, { parseSyntax, TranslationUnit } from './pkg/omgidl_wasm.js';

export { parseSyntax };

let initializing;

/** Pass WASM bytes when using a virtual filesystem. Browsers may also load the adjacent .wasm. */
export function initialize(bytes) {
  initializing ??= (bytes === undefined ? init() : init({ module_or_path: bytes })).catch(error => {
    initializing = undefined;
    throw error;
  });
  return initializing;
}

function encodedWidth(code) {
  if (code < 0x80) return 1;
  if (code < 0x800) return 2;
  return code < 0x10000 ? 3 : 4;
}

function lineAt(starts, offset) {
  let low = 0, high = starts.length;
  while (low + 1 < high) {
    const mid = Math.floor((low + high) / 2);
    if (starts[mid] <= offset) low = mid;
    else high = mid;
  }
  return low;
}

// One index entry per line. JS/editor columns count UTF-16 units, Rust spans count UTF-8 bytes.
class Source {
  constructor(text) {
    this.text = text;
    this.chars = [0];
    this.bytes = [0];
    let i = 0, byte = 0;
    while (i < text.length) {
      const code = text.codePointAt(i);
      byte += encodedWidth(code);
      i += code > 0xffff ? 2 : 1;
      if (code === 13 && text.charCodeAt(i) === 10) { i++; byte++; }
      if (code === 10 || code === 13) {
        this.chars.push(i);
        this.bytes.push(byte);
      }
    }
  }

  byteOffset({ line, character }) {
    if (!Number.isInteger(line) || line < 0 || line >= this.chars.length || !Number.isInteger(character) || character < 0) {
      throw new RangeError('Invalid editor position');
    }
    const start = this.chars[line];
    const end = Math.min(start + character, this.chars[line + 1] ?? this.text.length);
    let byte = this.bytes[line];
    for (let i = start; i < end;) {
      const code = this.text.codePointAt(i);
      const next = i + (code > 0xffff ? 2 : 1);
      if (next > end) break;
      byte += encodedWidth(code);
      i = next;
    }
    return byte;
  }

  position(byte) {
    const line = lineAt(this.bytes, byte);
    let i = this.chars[line];
    for (let at = this.bytes[line]; at < byte && i < this.text.length;) {
      const code = this.text.codePointAt(i);
      at += encodedWidth(code);
      if (at > byte) break;
      i += code > 0xffff ? 2 : 1;
    }
    return { line, character: i - this.chars[line] };
  }
}

class DocumentAnalysis {
  constructor(unit, sources) {
    this.unit = unit;
    this.sources = sources;
  }
  dispose() {
    this.unit?.free();
    this.unit = undefined;
    this.sources.clear();
  }
  containsFile(file) { return this.sources.has(file); }
  location(raw) {
    if (!raw) return undefined;
    const source = this.sources.get(raw.file);
    return { file: raw.file, range: { start: source.position(raw.start), end: source.position(raw.end) } };
  }
  diagnostics() {
    return this.unit.diagnostics().map(({ message, location }) => ({ message, ...this.location(location) }));
  }
  definition(file, position) {
    const source = this.sources.get(file);
    if (source) return this.location(this.unit.definition(file, source.byteOffset(position)));
  }
  includeOrigin(file, position) {
    const source = this.sources.get(file);
    if (source) return this.location(this.unit.include_origin(file, source.byteOffset(position)))?.range;
  }
  completions(file, position) {
    const source = this.sources.get(file);
    return source ? this.unit.completions(file, source.byteOffset(position)) : [];
  }
}

/**
 * Analyze one translation unit. resolveInclude returns {file, source} or undefined.
 * Rust awaits each active include before it evaluates the next directive.
 */
export async function analyze({ file, source, resolveInclude = () => undefined, signal }) {
  signal?.throwIfAborted();
  const sources = new Map([[file, new Source(source)]]);
  const cache = new Map();
  const unit = await TranslationUnit.load(file, source, async (from, target, angled) => {
    signal?.throwIfAborted();
    const key = JSON.stringify([from, target, angled]);
    if (!cache.has(key)) {
      const result = await resolveInclude(from, target, angled);
      signal?.throwIfAborted();
      if (result && !sources.has(result.file)) sources.set(result.file, new Source(result.source));
      cache.set(key, result ? [result.file, sources.get(result.file).text] : null);
    }
    return cache.get(key);
  });
  return new DocumentAnalysis(unit, sources);
}
