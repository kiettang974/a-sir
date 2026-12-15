import {execFileSync} from "node:child_process";
import {chromium} from "playwright";
import assert from "node:assert/strict";
const {html,results} = JSON.parse(execFileSync(process.env.PYTHON || "../.venv/bin/python",
  ["probe.py"],{maxBuffer:8e6, timeout:15000}));
const browser = await chromium.launch(process.env.CHROMIUM ? {executablePath: process.env.CHROMIUM} : {channel:"chrome"});
try {
  const page = await browser.newPage();
  page.setDefaultTimeout(4500);
  const errors = [];
  page.on("pageerror", e=>errors.push(e.message));
  page.on("request", r=>{if (/^https?:/.test(r.url())) errors.push(r.url())});
  await page.setContent('<iframe sandbox="allow-scripts" width="620" height="650"></iframe>');
  await page.evaluate(({source,original})=>{
    const note=structuredClone(original);
    const frame = document.querySelector("iframe");
    window.send = msg=>frame.contentWindow.postMessage({jsonrpc:"2.0",...msg},"*");
    window.onmessage = ({data})=>{
      if(data.method==="ui/initialize") window.send({id:data.id,result:{
        protocolVersion:data.params.protocolVersion,hostInfo:{name:"Test",version:"1"},
        hostCapabilities:{serverTools:{}},hostContext:{theme:"light"}}});
      if(data.method==="tools/call"){
        const {name,arguments:args}=data.params;
        let content={};
        if(name==="get_meeting_note") content=note;
        if(name==="update_action" && args.expected_revision===note.revision){
          note.actions[args.action_index].done=args.done;
          note.revision="updated";
        }
        if(name==="document_history") content={revision:note.revision,versions:["1700000000000000000"]};
        if(name==="restore_document" && args.expected_revision==="updated"){
          Object.assign(note,structuredClone(original));
        }
        window.send({id:data.id,result:{content:[],structuredContent:content}});
      }
      if(data.method==="ui/notifications/initialized") window.ready=true;
    };
    frame.srcdoc=source;
  },{source:html,original:results.get_meeting_note.structuredContent});
  await page.waitForFunction(()=>window.ready);
  const ui=page.frameLocator("iframe");
  const show = params=>page.evaluate(params=>window.send({method:"ui/notifications/tool-result",params}),params);
  await show(results.get_meeting_note);
  await ui.getByText("Đã chốt (1)").click();
  await ui.locator("summary").click();
  await ui.getByText(/Đồng ý/).waitFor();
  await ui.getByText("Công việc (2)").click();
  await ui.getByRole("button",{name:"Hoàn thành"}).first().click();
  await ui.getByText("Đã hoàn thành").waitFor();
  await ui.getByText("Lịch sử").click();
  await ui.getByText("Khôi phục",{exact:true}).click();
  await ui.getByText("Xác nhận khôi phục").click();
  await ui.getByText("Đã hoàn thành").waitFor({state:"detached"});
  await show(results.list_action_items);
  await ui.locator("select").first().selectOption("Lan");
  assert.equal(await ui.locator("article").count(),1);
  await ui.getByText("Chưa giao (1)").click();
  await ui.getByText("Duyệt <img src=x>").waitFor();
  assert.equal(await ui.locator("img").count(),0);
  await ui.locator("input").fill("xyz");
  await ui.getByText(/Không có kết quả/).waitFor();
  await page.locator("iframe").evaluate(f=>f.width=320);
  await ui.getByText("Chờ quyết định (1)").click();
  await ui.getByText("Ngày bàn giao").waitFor();
  assert(await ui.locator("body").evaluate(b=>b.scrollWidth<=b.clientWidth));
  await show(results.get_diagram);
  await ui.getByLabel("Phóng to").click();
  await ui.getByText("150%").waitFor();
  await ui.locator("img").evaluate(img=>img.decode());
  await ui.getByLabel("Phóng to").click();
  const frame = ui.locator("figure");
  assert(await frame.evaluate(f=>f.scrollHeight > f.clientHeight || f.scrollWidth > f.clientWidth));
  await ui.getByText("Đặt lại").click();
  await ui.getByText("100%").waitFor();
  await show({content:results.get_meeting_note.content});
  await ui.getByText("Hẹn lịch kiểm thử").waitFor();
  await show({content:[],isError:true});
  await ui.getByText(/Không đọc được/).waitFor();
  assert.deepEqual(errors,[]);
  console.log("PASS: stdio, sandbox handshake, notes, filters, mobile, SVG, text fallback, error state");
} finally {
  await browser.close();
}
