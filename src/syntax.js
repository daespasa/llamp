import hljs from "highlight.js/lib/core";
import javascript from "highlight.js/lib/languages/javascript";
import php from "highlight.js/lib/languages/php";
import ini from "highlight.js/lib/languages/ini";
import sql from "highlight.js/lib/languages/sql";
import json from "highlight.js/lib/languages/json";
import typescript from "highlight.js/lib/languages/typescript";
import bash from "highlight.js/lib/languages/bash";
import css from "highlight.js/lib/languages/css";
import xml from "highlight.js/lib/languages/xml";
import python from "highlight.js/lib/languages/python";
import rust from "highlight.js/lib/languages/rust";

for (const [name, grammar] of Object.entries({
  javascript,
  php,
  ini,
  sql,
  json,
  typescript,
  bash,
  css,
  xml,
  python,
  rust,
}))
  hljs.registerLanguage(name, grammar);
export const highlight = (source, language) =>
  hljs.highlight(source, { language, ignoreIllegals: true }).value;
