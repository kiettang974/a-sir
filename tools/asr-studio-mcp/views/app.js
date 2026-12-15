import { App } from "@modelcontextprotocol/ext-apps";

const app = new App({name:"ASR Studio", version:"1.0.0"});
const root = document.querySelector("main");

function el(tag, ...children) {
  const node = document.createElement(tag);
  node.append(...children.filter(x => x != null && x !== ""));
  return node;
}

function button(text, click, label = text) {
  const b = el("button", text);
  b.setAttribute("aria-label", label);
  b.onclick = click;
  return b;
}

function describe(value) {
  if (typeof value !== "object" || !value) return String(value ?? "");
  return [value.time, value.quote || value.item || value.text || value.title, value.reason]
    .filter(Boolean).join(" · ") || JSON.stringify(value);
}

function row(item, toggle) {
  if (typeof item !== "object" || !item) return el("article", describe(item));
  const node = el("article", el("strong", item.task || item.title || describe(item)));
  if ("task" in item) {
    node.append(el("p", item.owner || "Chưa giao", " · ", item.deadline || item.due || "Chưa có hạn"));
    if (item.done) node.append(el("small","Đã hoàn thành"));
    if (toggle) node.append(el("nav",toggle(item)));
  }
  for (const line of [item.agreed, item.reason, item.note]) {
    if (line) node.append(el("p", line));
  }
  if (item.recording_id) node.append(el("small", item.recording_id));
  for (const value of item.uncertain || []) node.append(el("small", "Cần xác nhận · ", describe(value)));
  if (item.evidence?.length) {
    node.append(el("details", el("summary", "Trích dẫn (" + item.evidence.length + ")"),
      ...item.evidence.map(e => el("blockquote", describe(e)))));
  }
  return node;
}

function selectFilter(label, values) {
  const menu = el("select", new Option(label, ""));
  menu.setAttribute("aria-label", label);
  for (const value of new Set(values.filter(Boolean))) menu.add(new Option(value, value));
  return menu;
}

function list(data, note, toggle, selected) {
  const actions = data.actions || [];
  const groups = note ? [
    ["Thảo luận", data.discussion], ["Đã chốt", data.agreed_items],
    ["Công việc", actions], ["Chờ quyết định", data.pending_items]
  ] : [
    ["Công việc", actions], ["Chưa giao", actions.filter(a => !a.owner)],
    ["Chờ quyết định", data.pending]
  ];
  const tabs = el("nav");
  const search = el("input");
  search.type = "search";
  search.placeholder = "Tìm trong mục này";
  search.setAttribute("aria-label", search.placeholder);
  const owner = selectFilter("Mọi người phụ trách", actions.map(a => a.owner));
  const deadline = selectFilter("Mọi thời hạn", actions.map(a => a.deadline));
  const filters = el("nav", search, owner, deadline);
  const result = el("section");
  result.setAttribute("aria-label", "Nội dung");
  let current = Math.max(0, groups.findIndex(([,items]) => items?.length));
  if (selected >= 0 && selected < groups.length) current = selected;
  function update() {
    const items = groups[current][1] || [];
    const query = search.value.trim().toLocaleLowerCase("vi");
    owner.hidden = items !== actions;
    deadline.hidden = note ? items !== actions : current === 2;
    const visible = items.filter(item =>
      (owner.hidden || !owner.value || item.owner === owner.value) &&
      (deadline.hidden || !deadline.value || item.deadline === deadline.value))
      .map(item=>row(item,toggle)).filter(node => !query || node.textContent.toLocaleLowerCase("vi").includes(query));
    result.replaceChildren(...visible);
    if (!visible.length) result.append(el("p", items.length ? "Không có kết quả phù hợp." : "Mục này chưa có nội dung."));
    result.scrollTop = 0;
    [...tabs.children].forEach((b,i) => b.setAttribute("aria-pressed", String(i === current)));
  }
  groups.forEach(([name,items],i) => tabs.append(button(name+" ("+(items?.length || 0)+")", () => {
    current = i;
    owner.value = deadline.value = search.value = "";
    update();
  })));
  search.oninput = owner.onchange = deadline.onchange = update;
  root.append(tabs, filters, result);
  update();
}

let disconnectDiagram;
function diagram(data, svg) {
  if (svg) {
    const image = el("img");
    image.alt = data.title || "Sơ đồ";
    image.draggable = false;

    const frame = el("figure", image);
    frame.tabIndex = 0;
    let scale = 1;
    // Fit tall flows as well as wide diagrams before applying user zoom.
    let aspect = 1;
    function resize() {
      const width = Math.min(frame.clientWidth, 380 * aspect);
      image.style.width = width * scale + "px";
    }
    image.onload = () => {
      aspect = image.naturalWidth / image.naturalHeight;
      resize();
    };
    image.onerror = () => frame.replaceChildren("Không tải được hình sơ đồ.");
    image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
    const observer = new ResizeObserver(resize);
    observer.observe(frame);
    disconnectDiagram = () => observer.disconnect();
    const value = el("output");
    const minus = button("−", () => zoom(scale / 1.5), "Thu nhỏ");
    const plus = button("+", () => zoom(scale * 1.5), "Phóng to");
    function zoom(next) {
      const ratio = next / scale;
      const x = frame.scrollLeft + Math.min(frame.clientWidth, image.clientWidth) / 2;
      const y = frame.scrollTop + frame.clientHeight / 2;
      scale = next;
      resize();
      value.value = Math.round(scale * 100) + "%";
      frame.scrollTo(x * ratio - frame.clientWidth / 2, y * ratio - frame.clientHeight / 2);
      minus.disabled = scale <= 0.5;
      plus.disabled = scale >= 5;
    }
    frame.onpointerdown = e => {
      if (e.pointerType === "mouse" && e.button === 0) frame.setPointerCapture(e.pointerId);
    };
    frame.onpointermove = e => {
      if (frame.hasPointerCapture(e.pointerId) && e.pointerType === "mouse")
        frame.scrollBy(-e.movementX,-e.movementY);
    };
    root.append(el("nav",minus,value,plus,button("Đặt lại", () => {
      zoom(1);
      frame.scrollTo(0,0);
    })), frame);
    zoom(1);
  } else root.append(el("p","Chưa có hình sơ đồ để hiển thị."));
  if (data.caption) root.append(el("p", data.caption));
  const labels = data.elements_summary?.map(e => e.text || [e.from,e.label,e.to].filter(Boolean).join(" → ")).filter(Boolean);
  for (const [name,items] of [["Cần xác nhận",data.uncertainties],["Giả định",data.assumptions],["Thành phần",labels]]) {
    if (items?.length) root.append(el("details",el("summary",name+" ("+items.length+")"),
      el("section",...items.map(item => el("article",describe(item))))));
  }
}

let stopSync;
function bindSync(data, graph, note, render) {
  if (!app.getHostCapabilities()?.serverTools) return;
  const id = data.recording_id;
  const kind = graph ? "diagram" : "note";
  const name = graph ? "get_diagram" : note ? "get_meeting_note" : "list_action_items";
  const args = id ? {recording_id:id} : data.filters;
  if (!args) return;
  if (graph && data.requested_variant) args.variant = data.requested_variant;
  const message = el("small");
  message.setAttribute("role","status");
  const history = el("div");
  let busy = false, stopped = false, paused = false;
  async function call(name, args) {
    const result = await app.callServerTool({name,arguments:args});
    if (stopped || result.isError || !result.structuredContent) throw new Error();
    return result;
  }
  async function run(fn) {
    if (busy || stopped) return;
    busy = true;
    message.textContent = "";
    try {
      await fn();
    } catch {
      paused = true;
      message.textContent = "Không đồng bộ được. Kiểm tra quyền hoặc tải lại bản mới trước khi sửa.";
    } finally {
      busy = false;
    }
  }
  async function refresh() {
    const next = await call(name,args);
    if (JSON.stringify(next.structuredContent) !== JSON.stringify(data)) {
      const tab = root.querySelector('button[aria-pressed="true"]');
      const index = tab ? [...tab.parentElement.children].indexOf(tab) : -1;
      render(next, index);
    }
  }
  const bar = el("nav",button("Tải lại",()=>run(async()=>{
    history.replaceChildren();
    await refresh();
    paused = false;
    message.textContent = "Đã tải bản mới nhất.";
  })));
  if (id && data.revision) {
    bar.append(button("Lịch sử",()=>run(async()=>{
      if (history.childElementCount) { history.replaceChildren(); return; }
      const params = {recording_id:id,kind};
      const {versions,revision} = (await call("document_history",params)).structuredContent;
      if (revision !== data.revision) throw new Error();
      if (!versions.length) { message.textContent = "Chưa có phiên bản cũ."; return; }
      const menu = el("select");
      menu.setAttribute("aria-label","Phiên bản");
      versions.forEach((v,i)=>menu.add(new Option(
        "#" + (versions.length-i) + " · " + new Date(Number(v)/1e6).toLocaleString("vi-VN"),v)));
      const restore = button("Khôi phục",()=>{
        const version = menu.value;
        history.replaceChildren(el("p","Lưu bản hiện tại vào lịch sử và khôi phục "+menu.selectedOptions[0].text+"?"),
          el("nav",button("Huỷ",()=>history.replaceChildren()),button("Xác nhận khôi phục",()=>run(async()=>{
            await call("restore_document",{...params,version,expected_revision:revision});
            history.replaceChildren();
            await refresh();
          }))));
      });
      history.append(el("nav",menu,restore));
    })));
  }
  root.append(bar,message,history);
  const timer = setInterval(()=>{
    if (!document.hidden && !history.childElementCount && !paused)
      run(refresh);
  },10000);
  stopSync = ()=>{ stopped = true; clearInterval(timer); };
  return item=>button(item.done ? "Mở lại" : "Hoàn thành",()=>run(async()=>{
    await call("update_action",{
      recording_id:item.recording_id || id,
      action_index:item.action_index ?? data.actions.indexOf(item),
      expected_revision:item.revision || data.revision,done:!item.done
    });
    await refresh();
  }));
}

function theme(context) {
  if (context?.theme) document.documentElement.style.colorScheme = context.theme;
}
app.onhostcontextchanged = theme;
function render(result, selected = -1) {
  stopSync?.();
  disconnectDiagram?.();
  disconnectDiagram = undefined;
  try {
    if (result.isError) throw new Error();
    const data = result.structuredContent ?? JSON.parse(result.content.find(c => c.type === "text").text);
    const graph = "nodes_count" in data;
    const note = "agreed_items" in data;
    const title = graph ? data.title || "Sơ đồ" : note ? "Biên bản cuộc họp" : "Công việc sau cuộc họp";
    root.replaceChildren(el("header",el("div","ASR Studio"), el("h1",title),
      el("small",data.recording_id), el("p",data.intro || data.summary)));
    const toggle = bindSync(data,graph,note,render);
    if (graph) diagram(data,result._meta?.diagramSvg);
    else list(data,note,toggle,selected);
  } catch {
    root.textContent = "Không đọc được kết quả. Hãy kiểm tra lại bản ghi.";
  }
}
app.ontoolresult = result=>render(result);
app.ontoolcancelled = () => { stopSync?.(); disconnectDiagram?.(); root.textContent = "Đã hủy yêu cầu."; };
app.connect().then(() => theme(app.getHostContext())).catch(() => {
  root.textContent = "Không kết nối được với ứng dụng trò chuyện.";
});
