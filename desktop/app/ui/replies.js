const drafts = new Map();

const REPLY_PROBLEM = {
  gone: "That notification has changed or gone, so your reply wasn't sent.",
  off: "Replies are turned off on your phone, so your reply wasn't sent.",
  failed: "Your phone couldn't send your reply.",
  unconfirmed: "Couldn't confirm your reply was sent. Check your phone before sending it again.",
};

function replyProblem(draft, result) {
  if (view.preferences.privacy) return REPLY_PROBLEM[result];
  return `${REPLY_PROBLEM[result]} To ${draft.title || draft.app}: “${draft.text}”`;
}

function replyTarget(key) {
  return view.notifications.find((item) => item.key === key);
}

function updateReply(draft) {
  const target = replyTarget(draft.key);
  const sending = draft.state === "sending";
  draft.input.disabled = sending;
  draft.button.disabled = sending || !target?.can_reply || !draft.input.value.trim();
  draft.button.textContent = sending ? "Sending" : "Send";
  const waiting = !sending && !target?.can_reply ? "You can't reply to this notification right now." : "";
  draft.status.textContent = draft.problem || waiting;
  draft.status.hidden = !draft.status.textContent;
}

function closeReply(key) {
  drafts.delete(key);
  renderNotifications();
}

async function sendReply(draft) {
  const target = replyTarget(draft.key);
  const text = draft.input.value;
  if (draft.state === "sending" || !target?.can_reply || !text.trim()) return;
  if (target.title !== draft.title) {
    draft.title = target.title;
    draft.problem = "This notification changed. Check it, then send again.";
    updateReply(draft);
    return;
  }
  Object.assign(draft, { text, time: target.time, state: "sending", problem: "" });
  updateReply(draft);
  try {
    await invoke("reply_to_notification", { key: draft.key, time: draft.time, text });
  } catch (error) {
    if (drafts.get(draft.key) !== draft) return;
    Object.assign(draft, { state: "editing", problem: String(error) });
    updateReply(draft);
  }
}

function replyForm(draft) {
  const form = element("form", "reply", "");
  const input = element("input", "", "");
  input.type = "text";
  input.maxLength = 1000;
  input.autocomplete = "off";
  input.placeholder = "Reply";
  input.setAttribute("aria-label", "Reply to " + (draft.title || draft.app));
  const button = element("button", "quiet", "Send");
  button.type = "submit";
  const status = element("p", "warning", "");
  status.setAttribute("role", "status");
  input.oninput = () => {
    draft.text = input.value;
    draft.problem = "";
    updateReply(draft);
  };
  input.onkeydown = (event) => {
    if (event.key === "Escape") closeReply(draft.key);
  };
  form.onsubmit = (event) => {
    event.preventDefault();
    sendReply(draft);
  };
  form.append(input, button, status);
  Object.assign(draft, { form, input, button, status });
  return form;
}

function openReply({ key, app, title, time }) {
  if (drafts.get(key)?.state === "sent") drafts.delete(key);
  if (!drafts.has(key)) {
    const draft = { key, app, title, time, text: "", state: "editing", problem: "" };
    replyForm(draft);
    drafts.set(key, draft);
  }
  renderNotifications();
  drafts.get(key)?.input.focus();
}

function replyRow(notification) {
  const draft = drafts.get(notification.key);
  if (!draft) return null;
  if (draft.state === "sent") return element("p", "reply-sent", "Reply handed to " + draft.app + " on your phone.");
  updateReply(draft);
  return draft.form;
}

function reviewReplies() {
  for (const draft of drafts.values()) {
    if (draft.state === "sending") {
      if (view.link !== "secured") finishReply({ key: draft.key, time: draft.time, result: null });
    } else if (view.preferences.privacy || !view.paired) {
      drafts.delete(draft.key);
    } else if (!replyTarget(draft.key)) {
      drafts.delete(draft.key);
      if (draft.state === "editing" && draft.text.trim()) report(replyProblem(draft, "gone"));
    }
  }
}

function finishReply({ key, time, result }) {
  const draft = drafts.get(key);
  if (!draft || draft.state !== "sending" || draft.time !== time) return;
  if (result === "sent") {
    draft.state = "sent";
    setTimeout(() => {
      if (drafts.get(key) === draft) closeReply(key);
    }, 5000);
  } else {
    const problem = result ?? "unconfirmed";
    draft.state = "editing";
    draft.problem = REPLY_PROBLEM[problem];
    const visible = !byId("notifications-view").hidden && replyTarget(key);
    if (!visible) report(replyProblem(draft, problem));
    if (!replyTarget(key)) drafts.delete(key);
  }
  renderNotifications();
}
