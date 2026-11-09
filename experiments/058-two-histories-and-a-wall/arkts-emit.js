// Emit ArkTS declarations the way the SDK's own build does, rather than the
// way `tsc.js` can.
//
// `tsc -p <config>` with the SDK's `compilerOptions.ets` block PARSES ArkUI -
// `build() { Column() { … } }` stops being a syntax error - but emitting
// declarations for a component then throws inside the SDK's own code:
//
//     TypeError: node.getChildren is not a function
//
// on API 18, 20 and 26 alike. The reason is that ets-loader is not a wrapper
// around tsc: the ArkUI rewrite is a TypeScript TRANSFORMER,
// `processUISyntax`, which its webpack plugin registers before emit. The CLI
// registers nothing, so the emitter meets a synthesized node nobody rewrote.
//
// So this does what the plugin does and nothing else: build a Program from the
// config the caller declared, and emit declarations with the SDK's own
// transformer in front.
//
//     node arkts-emit.js <tsconfig.json>
//
// ETS_LOADER points at the SDK's build-tools/ets-loader. Exits non-zero with
// the first diagnostic on failure, so the product's refusal reads the same as
// it does for any other compiler.
'use strict';

const path = require('path');

const loader = process.env.ETS_LOADER;
if (!loader) {
  console.error('error: ETS_LOADER must point at the SDK build-tools/ets-loader');
  process.exit(2);
}
// `-p <path>` as well as a bare path, because the product's config route
// passes the flag its ConfigFile declares and this stands in for tsc.
const args = process.argv.slice(2).filter((a) => a !== '-p' && a !== '--project');
const configPath = args[0];
if (!configPath) {
  console.error('error: a tsconfig path is required');
  process.exit(2);
}

const ts = require(path.join(loader, 'node_modules', 'typescript'));

// The transformer, out of the SDK. Required lazily and reported rather than
// thrown, because which lib file holds it is an SDK detail and a changed
// layout should name itself.
let processUISyntax = null;
try {
  processUISyntax = require(path.join(loader, 'lib', 'process_ui_syntax.js')).processUISyntax;
} catch (e) {
  console.error('error: could not load the SDK UI transformer: ' + e.message);
  process.exit(2);
}
if (typeof processUISyntax !== 'function') {
  console.error('error: process_ui_syntax.js has no processUISyntax export');
  process.exit(2);
}

const read = ts.readConfigFile(configPath, ts.sys.readFile);
if (read.error) {
  console.error('error: ' + ts.flattenDiagnosticMessageText(read.error.messageText, '\n'));
  process.exit(2);
}
const parsed = ts.parseJsonConfigFileContent(
  read.config, ts.sys, path.dirname(path.resolve(configPath)));
if (parsed.errors && parsed.errors.length) {
  console.error('error: ' + ts.flattenDiagnosticMessageText(parsed.errors[0].messageText, '\n'));
  process.exit(2);
}

const program = ts.createProgram(parsed.fileNames, parsed.options);

// Diagnostics first, and only the ones that are about the code rather than
// about the SDK's own declarations: a route that emitted from a program with
// real errors would publish a surface the build never produces.
const diagnostics = ts.getPreEmitDiagnostics(program).filter(
  (d) => !(d.file && /[\\/](api|kits|arkts|component)[\\/]/.test(d.file.fileName)));
if (diagnostics.length) {
  const d = diagnostics[0];
  let where = '';
  if (d.file && d.start !== undefined) {
    const at = d.file.getLineAndCharacterOfPosition(d.start);
    where = d.file.fileName + '(' + (at.line + 1) + ',' + (at.character + 1) + '): ';
  }
  console.error(where + 'error TS' + d.code + ': '
                + ts.flattenDiagnosticMessageText(d.messageText, '\n'));
  process.exit(1);
}

let emitted = 0;
let result;
try {
  result = program.emit(
    undefined,
    (fileName, text) => {
      ts.sys.writeFile(fileName, text);
      emitted += 1;
    },
    undefined,
    /* emitOnlyDtsFiles */ true,
    { before: [processUISyntax(program)] });
} catch (e) {
  // The crash this script exists to avoid. If it still happens, say which
  // file and stop - a half-emitted declaration set is not a surface.
  console.error('error: the SDK transformer threw: ' + (e && e.message));
  process.exit(1);
}

if (result && result.diagnostics && result.diagnostics.length) {
  const d = result.diagnostics[0];
  console.error('error TS' + d.code + ': '
                + ts.flattenDiagnosticMessageText(d.messageText, '\n'));
  process.exit(1);
}
if (!emitted) {
  console.error('error: the compiler emitted no declaration file');
  process.exit(1);
}
