import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { extname } from "node:path";
import { pathToFileURL } from "node:url";

const ALLOWED_MARKDOWN = new Set(["README.md"]);

const isIdentChar = (ch) => /[A-Za-z0-9_]/.test(ch);

function lineColAt(src, index) {
  let line = 1;
  let col = 1;
  for (let i = 0; i < index; i++) {
    if (src[i] === "\n") {
      line++;
      col = 1;
    } else {
      col++;
    }
  }
  return { line, col };
}

export function findRustComments(src) {
  const spans = [];
  const n = src.length;
  let i = 0;
  while (i < n) {
    const ch = src[i];
    const next = src[i + 1];

    if (ch === "/" && next === "/") {
      const start = i;
      i += 2;
      while (i < n && src[i] !== "\n") i++;
      spans.push({ start, end: i });
      continue;
    }

    if (ch === "/" && next === "*") {
      const start = i;
      i += 2;
      let depth = 1;
      while (i < n && depth > 0) {
        if (src[i] === "/" && src[i + 1] === "*") {
          depth++;
          i += 2;
        } else if (src[i] === "*" && src[i + 1] === "/") {
          depth--;
          i += 2;
        } else {
          i++;
        }
      }
      spans.push({ start, end: i });
      continue;
    }

    if (
      (ch === "r" || ((ch === "b" || ch === "c") && next === "r")) &&
      (i === 0 || !isIdentChar(src[i - 1]))
    ) {
      let j = ch === "r" ? i + 1 : i + 2;
      let hashes = 0;
      while (j < n && src[j] === "#") {
        hashes++;
        j++;
      }
      if (j < n && src[j] === '"') {
        i = j + 1;
        const closing = '"' + "#".repeat(hashes);
        const closeIdx = src.indexOf(closing, i);
        i = closeIdx === -1 ? n : closeIdx + closing.length;
        continue;
      }
    }

    if (ch === '"') {
      i++;
      while (i < n) {
        if (src[i] === "\\") {
          i += 2;
        } else if (src[i] === '"') {
          i++;
          break;
        } else {
          i++;
        }
      }
      continue;
    }

    if (ch === "'") {
      if (next === "\\") {
        i += 2;
        while (i < n && src[i] !== "'") {
          if (src[i] === "\\") i += 2;
          else i++;
        }
        if (i < n) i++;
        continue;
      }
      if (i + 2 < n && src[i + 2] === "'" && next !== "\n") {
        i += 3;
        continue;
      }
      const cp = src.codePointAt(i + 1);
      if (cp !== undefined && cp > 0xffff && i + 3 < n && src[i + 3] === "'") {
        i += 4;
        continue;
      }
    }

    i++;
  }
  return spans;
}

const REGEX_PRECEDERS = new Set([
  "",
  "(",
  "[",
  "{",
  ",",
  ";",
  ":",
  "=",
  "!",
  "?",
  "&",
  "|",
  "^",
  "~",
  "+",
  "-",
  "*",
  "%",
  "<",
  ">",
]);

const REGEX_KEYWORDS = new Set([
  "return",
  "case",
  "throw",
  "in",
  "of",
  "typeof",
  "void",
  "delete",
  "new",
  "else",
  "do",
  "yield",
  "await",
]);

export function findJsComments(src) {
  const spans = [];
  const n = src.length;
  let i = 0;
  let lastToken = "";
  const templateDepths = [];

  while (i < n) {
    const ch = src[i];
    const next = src[i + 1];

    if (ch === "/" && next === "/") {
      const start = i;
      i += 2;
      while (i < n && src[i] !== "\n") i++;
      spans.push({ start, end: i });
      continue;
    }

    if (ch === "/" && next === "*") {
      const start = i;
      i += 2;
      while (i < n && !(src[i] === "*" && src[i + 1] === "/")) i++;
      if (i < n) i += 2;
      spans.push({ start, end: i });
      continue;
    }

    if (ch === '"' || ch === "'") {
      const quote = ch;
      i++;
      while (i < n) {
        if (src[i] === "\\") i += 2;
        else if (src[i] === quote) {
          i++;
          break;
        } else i++;
      }
      lastToken = "str";
      continue;
    }

    if (ch === "`") {
      i++;
      while (i < n) {
        if (src[i] === "\\") {
          i += 2;
        } else if (src[i] === "`") {
          i++;
          break;
        } else if (src[i] === "$" && src[i + 1] === "{") {
          i += 2;
          templateDepths.push(0);
          lastToken = "{";
          break;
        } else {
          i++;
        }
      }
      continue;
    }

    if (templateDepths.length > 0 && ch === "{") {
      templateDepths[templateDepths.length - 1]++;
      lastToken = "{";
      i++;
      continue;
    }

    if (templateDepths.length > 0 && ch === "}") {
      if (templateDepths[templateDepths.length - 1] === 0) {
        templateDepths.pop();
        i++;
        while (i < n) {
          if (src[i] === "\\") {
            i += 2;
          } else if (src[i] === "`") {
            i++;
            lastToken = "str";
            break;
          } else if (src[i] === "$" && src[i + 1] === "{") {
            i += 2;
            templateDepths.push(0);
            lastToken = "{";
            break;
          } else {
            i++;
          }
        }
        continue;
      } else {
        templateDepths[templateDepths.length - 1]--;
        lastToken = "}";
        i++;
        continue;
      }
    }

    if (
      ch === "/" &&
      (REGEX_PRECEDERS.has(lastToken) || REGEX_KEYWORDS.has(lastToken))
    ) {
      let j = i + 1;
      let inClass = false;
      let valid = false;
      while (j < n && src[j] !== "\n") {
        if (src[j] === "\\") {
          j += 2;
          continue;
        }
        if (src[j] === "[") inClass = true;
        else if (src[j] === "]") inClass = false;
        else if (src[j] === "/" && !inClass) {
          j++;
          while (j < n && /[a-z]/i.test(src[j])) j++;
          valid = true;
          break;
        }
        j++;
      }
      if (valid) {
        i = j;
        lastToken = "regex";
        continue;
      }
    }

    if (/\s/.test(ch)) {
      i++;
      continue;
    }

    if (isIdentChar(ch) || ch === "$") {
      const start = i;
      while (i < n && (isIdentChar(src[i]) || src[i] === "$")) i++;
      lastToken = src.slice(start, i);
      continue;
    }

    if (ch === "=" && next === ">") {
      lastToken = "=";
      i += 2;
      continue;
    }

    lastToken = ch;
    i++;
  }
  return spans;
}

export function findCssIssues(src) {
  const comments = [];
  const importants = [];
  const n = src.length;
  let i = 0;

  while (i < n) {
    const ch = src[i];
    if (ch === "/" && src[i + 1] === "*") {
      const start = i;
      i += 2;
      while (i < n && !(src[i] === "*" && src[i + 1] === "/")) i++;
      if (i < n) i += 2;
      comments.push({ start, end: i });
      continue;
    }
    if (ch === '"' || ch === "'") {
      const quote = ch;
      i++;
      while (i < n) {
        if (src[i] === "\\") i += 2;
        else if (src[i] === quote) {
          i++;
          break;
        } else i++;
      }
      continue;
    }
    if (
      ch === "!" &&
      src.slice(i, i + 10).toLowerCase() === "!important"
    ) {
      importants.push(i);
      i += 10;
      continue;
    }
    i++;
  }
  return { comments, importants };
}

function run() {
  const tracked = execFileSync("git", ["ls-files"], { encoding: "utf8" })
    .split(/\r?\n/)
    .map((s) => s.trim())
    .filter(Boolean);

  const errors = [];

  for (const file of tracked) {
    const ext = extname(file).toLowerCase();

    if (ext === ".md" && !ALLOWED_MARKDOWN.has(file)) {
      errors.push(`${file}:1:1 No extra Markdown files (only root README.md is allowed).`);
      continue;
    }

    if (ext === ".rs") {
      const src = readFileSync(file, "utf8");
      for (const span of findRustComments(src)) {
        const { line, col } = lineColAt(src, span.start);
        errors.push(`${file}:${line}:${col} No comments: let the code say it.`);
      }
    } else if (ext === ".ts" || ext === ".tsx" || ext === ".js" || ext === ".mjs" || ext === ".cjs") {
      const src = readFileSync(file, "utf8");
      for (const span of findJsComments(src)) {
        const { line, col } = lineColAt(src, span.start);
        errors.push(`${file}:${line}:${col} No comments: let the code say it.`);
      }
    } else if (ext === ".css") {
      const src = readFileSync(file, "utf8");
      const { comments, importants } = findCssIssues(src);
      for (const span of comments) {
        const { line, col } = lineColAt(src, span.start);
        errors.push(`${file}:${line}:${col} No comments: let the code say it.`);
      }
      for (const idx of importants) {
        const { line, col } = lineColAt(src, idx);
        errors.push(`${file}:${line}:${col} Avoid !important in CSS.`);
      }
    }
  }

  if (errors.length > 0) {
    for (const err of errors) console.error(err);
    console.error(`\nRepo lint failed with ${errors.length} issue(s).`);
    process.exit(1);
  }

  console.log(`Repo lint passed (${tracked.length} tracked files checked: 0 comments, 0 stray markdown, 0 !important).`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  run();
}
