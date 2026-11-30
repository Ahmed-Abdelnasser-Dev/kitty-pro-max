import { describe, expect, it } from "vitest";
import { basename, isRoot, joinPath, parentDir } from "./paths";

describe("parentDir", () => {
  it("handles POSIX paths", () => {
    expect(parentDir("/home/a/b")).toBe("/home/a");
    expect(parentDir("/home")).toBe("/");
    expect(parentDir("/")).toBeNull();
    expect(parentDir("/home/a/")).toBe("/home");
  });

  it("handles Windows drive paths and stops at the drive root", () => {
    expect(parentDir("C:\\Users\\x")).toBe("C:\\Users");
    expect(parentDir("C:\\Users")).toBe("C:\\");
    expect(parentDir("C:\\")).toBeNull();
    expect(parentDir("C:\\Users\\x\\")).toBe("C:\\Users");
  });

  it("handles UNC paths and stops at the share root", () => {
    expect(parentDir("\\\\srv\\share\\dir")).toBe("\\\\srv\\share");
    expect(parentDir("\\\\srv\\share\\dir\\sub")).toBe("\\\\srv\\share\\dir");
    expect(parentDir("\\\\srv\\share")).toBeNull();
  });

  it("never returns an empty string or a bare drive letter", () => {
    for (const p of ["/", "/a", "C:\\", "C:\\a", "\\\\srv\\share", "\\\\srv\\share\\a"]) {
      const parent = parentDir(p);
      expect(parent === null || (parent !== "" && !/^[A-Za-z]:$/.test(parent))).toBe(true);
    }
  });
});

describe("isRoot", () => {
  it("is true for roots only", () => {
    expect(isRoot("/")).toBe(true);
    expect(isRoot("C:\\")).toBe(true);
    expect(isRoot("\\\\srv\\share")).toBe(true);
    expect(isRoot("/home")).toBe(false);
    expect(isRoot("C:\\Users")).toBe(false);
    expect(isRoot("\\\\srv\\share\\dir")).toBe(false);
  });
});

describe("joinPath", () => {
  it("uses the separator of the directory", () => {
    expect(joinPath("C:\\a", "b")).toBe("C:\\a\\b");
    expect(joinPath("C:\\", "b")).toBe("C:\\b");
    expect(joinPath("/a", "b")).toBe("/a/b");
    expect(joinPath("/", "b")).toBe("/b");
  });
});

describe("basename", () => {
  it("returns the last segment", () => {
    expect(basename("C:\\a\\b.txt")).toBe("b.txt");
    expect(basename("/a/b.txt")).toBe("b.txt");
    expect(basename("/a/b/")).toBe("b");
    expect(basename("/")).toBe("");
  });
});
