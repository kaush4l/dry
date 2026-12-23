// The life of the Java lane as built: who acts, in what order, from the lane's start to its end.
// Read from the code by hand; every step names the place in the code it was read from.
// The objects a step happens in are the lanes of the drawing (`on`); `to` is the one it calls, when another.
window.BUILT_LIFE = {
  actors: [
    { id: "spring", label: "Spring", note: "the lane process" },
    { id: "api", label: "InstanceApi", note: "one, made by Spring" },
    { id: "instances", label: "Instances", note: "one, made by Spring" },
    { id: "instance", label: "Instance", note: "one per conversation" },
    { id: "worker", label: "worker thread", note: "one per Instance, only while there is work" },
    { id: "agent", label: "Agent", note: "one per Instance; pure: want(run), hear(run)" },
    { id: "model", label: "ModelClient → ModelApi", note: "one, shared by all" },
    { id: "tools", label: "Tools", note: "static, no object" },
    { id: "events", label: "Events", note: "one, shared by all" },
    { id: "disk", label: "disk", note: "LANE_STATE folder" },
  ],
  stages: [
    {
      id: "boot", title: "The lane starts",
      steps: [
        { id: "boot.beans", on: "spring", says: "makes Telemetry, EngineFiles, ModelClient, Events, then Instances", at: "AppConfig.java:33-79" },
        { id: "boot.api", on: "model", says: "reads the model file and picks one ModelApi: Chat, Messages, Responses or Command", at: "ModelClient.java" },
        { id: "boot.engines", on: "instances", to: "disk", says: "reads every engine file from shared/engines", at: "Instances.java" },
        { id: "boot.readBack", on: "instances", to: "disk", says: "reads ids.json and each instances/*/instance.json", at: "Instances.java:98" },
        { id: "boot.restore", on: "instance", says: "made again from disk; a tool step allowed but never answered is closed as failed", at: "Instance.java:72-93" },
        { id: "boot.resume", on: "instance", to: "worker", says: "resume(): starts its worker if the run has work", at: "Instance.java:438" },
      ],
    },
    {
      id: "new", title: "A new conversation (POST /v1/instances)",
      steps: [
        { id: "new.call", on: "api", to: "instances", says: "start(engine, name, words, mode, pace)", at: "InstanceApi.java" },
        { id: "new.id", on: "instances", to: "disk", says: "counts it: id = engine-n, kept in ids.json", at: "Instances.java:62-70" },
        { id: "new.agent", on: "instances", to: "agent", says: "makes an Agent for this engine and mode", at: "Instances.java:94" },
        { id: "new.object", on: "instances", to: "instance", says: "makes the Instance and its work folder, puts it in its map", at: "Instances.java:76-79" },
        { id: "new.say", on: "instance", says: "the first words are said (as POST say)", at: "Instances.java:80" },
      ],
    },
    {
      id: "say", title: "The person says something (POST say)",
      steps: [
        { id: "say.held", on: "instance", says: "held, if the worker is out on a job or a tool waits", at: "Instance.java:277" },
        { id: "say.hear", on: "instance", to: "agent", says: "else hear(run, Said) gives the next run", at: "Instance.java:237" },
        { id: "say.keep", on: "instance", to: "disk", says: "keeps instance.json (every change)", at: "Instance.java:513" },
        { id: "say.tell", on: "instance", to: "events", says: "publishes the moment and the summary", at: "Instance.java:250" },
        { id: "say.nudge", on: "instance", to: "worker", says: "nudge(): starts a worker if none runs and the host has work", at: "Instance.java:99" },
      ],
    },
    {
      id: "turn", title: "A turn: the worker goes round (at most 200 steps)",
      loop: true,
      steps: [
        { id: "turn.take", on: "worker", to: "agent", says: "under the lock: waits(run), want(run) → the job", at: "Instance.java:157" },
        { id: "turn.ask", on: "worker", to: "model", says: "Want.Model: builds the prompt with artifacts, asks; words grow to the page 20 a second", at: "Instance.java:187" },
        { id: "turn.tool", on: "worker", to: "tools", says: "Want.Tool: runs the tool in the work folder", at: "Instance.java:200" },
        { id: "turn.hear", on: "worker", to: "agent", says: "under the lock: hear(run, heard) → next run, a moment", at: "Instance.java:222" },
        { id: "turn.keep", on: "instance", to: "disk", says: "keeps instance.json", at: "Instance.java:513" },
        { id: "turn.tell", on: "instance", to: "events", says: "publishes the moment", at: "Instance.java:250" },
        { id: "turn.end", on: "worker", says: "ends when the run waits for the person, a yes/no, the page, or nothing", at: "Instance.java:159" },
      ],
    },
    {
      id: "stop", title: "Stop (POST stop)",
      steps: [
        { id: "stop.cancel", on: "instance", to: "worker", says: "interrupts the worker's job; what it brings back is dropped", at: "Instance.java:354" },
        { id: "stop.hear", on: "instance", to: "agent", says: "hear(run, Stopped)", at: "Instance.java:329" },
      ],
    },
    {
      id: "delete", title: "Delete (DELETE /v1/instances/{id})",
      steps: [
        { id: "delete.remove", on: "instances", to: "instance", says: "remove(): cancels, waits up to 2 s for the worker", at: "Instance.java:338" },
        { id: "delete.gone", on: "instances", to: "events", says: "publishes gone", at: "Instances.java:87" },
        { id: "delete.disk", on: "instances", to: "disk", says: "deletes the folder, instance.json first", at: "Instances.java:88" },
      ],
    },
    {
      id: "end", title: "The lane stops (SIGTERM)",
      steps: [
        { id: "end.now", on: "spring", says: "ends at once (server.shutdown=immediate); runs stay on disk for the next start", at: "application.properties" },
      ],
    },
  ],
};
