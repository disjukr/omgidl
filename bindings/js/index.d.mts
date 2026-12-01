/** A half-open range of UTF-8 bytes within the input to parseSyntax. */
export interface Span { start: number; end: number }
export interface Token {
  kind: 'identifier' | 'keyword' | 'scope' | 'number' | 'string' | 'character' | 'punctuation' | 'invalid';
  span: Span;
}
export interface SyntaxNode {
  kind: 'declaration' | 'type' | 'scopedName' | 'declarator' | 'parameters' | 'annotation' |
    'literal' | 'unaryExpression' | 'binaryExpression' | 'parenthesizedExpression' | 'error';
  span: Span;
  children: number[];
}
export interface Declaration {
  kind: string;
  name: string;
  scope: string[];
  nameSpan: Span;
  span: Span;
  bodySpan?: Span;
  bases: Span[];
  forward: boolean;
}
export interface Parsed {
  tokens: Token[];
  syntax: SyntaxNode[];
  roots: number[];
  symbols: Declaration[];
  diagnostics: { span: Span; message: string }[];
}
export function parseSyntax(source: string): Parsed;
export function initialize(bytes?: BufferSource | WebAssembly.Module): Promise<unknown>;
export interface Position { line: number; character: number }
export interface Location { file: string; range: { start: Position; end: Position } }
export interface SourceFile { file: string; source: string }
export interface Analysis {
  diagnostics(): (Location & { message: string })[];
  definition(file: string, position: Position): Location | undefined;
  includeOrigin(file: string, position: Position): Location['range'] | undefined;
  completions(file: string, position: Position): { label: string; kind: string }[];
  containsFile(file: string): boolean;
  dispose(): void;
}
export function analyze(input: SourceFile & {
  resolveInclude?: (from: string, target: string, angled: boolean) => SourceFile | undefined | Promise<SourceFile | undefined>;
  signal?: AbortSignal;
}): Promise<Analysis>;
