import { spawnSync } from "node:child_process";

it("loads the Vite config without native loader or module.register warnings", () => {
  const result = spawnSync(
    process.execPath,
    [
      "--input-type=module",
      "--eval",
      `import { resolveConfig } from "vite";
       const config = await resolveConfig({}, "serve");
       if (!config.configFile) throw new Error("Missing Vite config");`,
    ],
    { encoding: "utf8" }
  );

  expect(result.stderr).not.toMatch(/VITE_CONFIG_NATIVE_IGNORE_WARNING|DEP0205/);
  expect(result.status).toBe(0);
});
