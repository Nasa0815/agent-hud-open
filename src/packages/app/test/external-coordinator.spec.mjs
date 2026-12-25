import { test, expect } from "@playwright/test";
import { build } from "vite";
import { dirname, join } from "node:path";

test.use({
  launchOptions: {
    executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
  },
});

test("the active Agents page exposes owner-controlled coordinator grants", async ({
  page,
}) => {
  const entry = join(import.meta.dirname, "coordinator-fixture.jsx");
  const [bundle] = await build({
    configFile: false,
    root: dirname(import.meta.dirname),
    resolve: { dedupe: ["react", "react-dom"] },
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
    logLevel: "error",
    build: {
      write: false,
      lib: { entry, name: "CoordinatorFixture", formats: ["iife"] },
    },
    plugins: [
      {
        name: "coordinator-fixture",
        resolveId: (id) => (id === entry ? id : null),
        load: (id) =>
          id === entry
            ? `
        import React from "react";
        import {createRoot} from "react-dom/client";
        import {TooltipProvider} from "@agent-hud/ui/components/tooltip";
        import {AgentsPage} from "../src/settings/brands/AgentsPage";
        window.calls=[];
        const sessions=[
          {id:"test",source:"claude",title:"Sample session",project:"D:/Genting"},
          {id:"archived",source:"codex",title:"Archived session",archived:true},
          {id:"child",source:"claude",title:"Child session",parentId:"test"}
        ];
        function Fixture(){
          const [settings,setSettings]=React.useState({agentMessages:false});
          const [mode,setMode]=React.useState("live");
          window.demo=()=>setMode("demo");
          const action=React.useCallback(async(method,params)=>{
            if(method==="brand_rows"||method==="custom_agents")return [];
            if(method==="coordinator_owner"&&params.action==="pair_status")return window.paired??{supported:true,paired:false};
            window.calls.push({method,params});
            if(method==="coordinator_owner"&&params.action==="pair"){
              window.paired={supported:true,paired:true,name:params.name,projects:params.projects.map(p=>[p.source,p.project])};
              return window.paired;
            }
            if(method==="coordinator_owner"&&params.action==="revoke_pair"){
              window.paired={supported:true,paired:false};
              return window.paired;
            }
            if(method==="set_setting"){
              setSettings(old=>({...old,[params.key]:params.value}));
            }
            if(method==="coordinator_owner"&&params.action==="issue"){
              return {token:"fixture-only-token"};
            }
          },[]);
          return <TooltipProvider><AgentsPage snapshot={{mode,settings,sessions,clients:[],sources:[]}} action={action} layout={{}} onLayout={async()=>{}}/></TooltipProvider>;
        }
        createRoot(document.body).render(<Fixture/>);
        `
            : null,
      },
    ],
  });
  await page.setContent("<!doctype html><body></body>");
  await page.addScriptTag({ content: bundle.output[0].code });
  const enable = page.getByRole("switch", { name: "Enable agent messaging" });
  const grant = page.getByRole("button", { name: "Grant selected sessions" });
  await expect(
    page.getByText("External coordinator (experimental)"),
  ).toBeVisible();
  await expect(enable).not.toBeChecked();
  await expect(grant).toBeDisabled();
  await expect(page.getByText("Archived session")).toHaveCount(0);
  await expect(page.getByText("Child session")).toHaveCount(0);
  await page
    .getByRole("textbox", { name: "Coordinator name", exact: true })
    .fill("Nasa");
  await page.getByRole("checkbox", { name: "claude: Sample session" }).check();
  await expect(grant).toBeDisabled();
  expect(await page.evaluate(() => window.calls)).toEqual([]);
  await enable.click();
  await expect(grant).toBeEnabled();
  await grant.click();
  await expect(page.getByLabel("Coordinator grant token")).toHaveAttribute(
    "type",
    "password",
  );
  await expect(page.getByRole("button", { name: "Copy token" })).toBeVisible();
  await page.getByRole("button", { name: "Revoke", exact: true }).click();
  await expect(page.getByLabel("Coordinator grant token")).toHaveCount(0);
  expect(await page.evaluate(() => window.calls)).toEqual([
    { method: "set_setting", params: { key: "agentMessages", value: true } },
    {
      method: "coordinator_owner",
      params: {
        action: "issue",
        name: "Nasa",
        targets: [{ source: "claude", id: "test" }],
      },
    },
    { method: "coordinator_owner", params: { action: "revoke" } },
  ]);
  const pair = page.getByRole("button", { name: "Pair selected projects" });
  await expect(pair).toBeDisabled();
  await page
    .getByRole("textbox", { name: "Trusted coordinator name" })
    .fill("Nasa");
  await page.getByRole("checkbox", { name: "claude: D:/Genting" }).check();
  await expect(pair).toBeEnabled();
  await pair.click();
  await expect(page.getByText("Paired: Nasa")).toBeVisible();
  await expect(page.getByLabel("Coordinator grant token")).toHaveCount(0);
  expect(await page.evaluate(() => window.calls.at(-1))).toEqual({
    method: "coordinator_owner",
    params: {
      action: "pair",
      name: "Nasa",
      projects: [{ source: "claude", project: "D:/Genting" }],
    },
  });
  await page.getByRole("button", { name: "Revoke trusted pairing" }).click();
  await expect(page.getByText("Paired: Nasa")).toHaveCount(0);
  expect(await page.evaluate(() => window.calls.at(-1))).toEqual({
    method: "coordinator_owner",
    params: { action: "revoke_pair" },
  });
  await page.evaluate(() => window.demo());
  await expect(
    page.getByText("External coordinator (experimental)"),
  ).toHaveCount(0);
});
