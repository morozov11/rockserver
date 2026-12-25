import { readFile } from "node:fs/promises";
import ts from "typescript";

const transpile = async (relativePath) => {
  const source = await readFile(new URL(relativePath, import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 },
  });
  return import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);
};

let cached;

/** Loads the browser API, recording paging, and HA helper modules as ESM. */
export const loadRecordingModules = () => {
  cached ??= Promise.all([
    transpile("../../src/api.ts"),
    transpile("../../src/recordingPaging.ts"),
    transpile("../../src/homeAssistantRecording.ts"),
  ]).then(([apiModule, pagingModule, haModule]) => ({ apiModule, pagingModule, haModule }));
  return cached;
};
