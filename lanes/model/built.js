// Written by model/extract.ts from the Java lane's sources; do not edit.
window.BUILT = {
 "lane": "java",
 "at": "2026-12-18T00:29:10.193Z",
 "types": [
  {
   "name": "AppConfig",
   "pkg": "(root)",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/AppConfig.java",
   "line": 30,
   "lines": 39
  },
  {
   "name": "Application",
   "pkg": "(root)",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/Application.java",
   "line": 8,
   "lines": 6
  },
  {
   "name": "Bodies",
   "pkg": "api",
   "form": "interface",
   "kind": "interface",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/Bodies.java",
   "line": 8,
   "lines": 11
  },
  {
   "name": "Hello",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Bodies",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/Bodies.java",
   "line": 9,
   "lines": 11
  },
  {
   "name": "Start",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Bodies",
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "mode",
     "type": "Mode",
     "many": false
    },
    {
     "name": "pace",
     "type": "Pace",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/api/Bodies.java",
   "line": 11,
   "lines": 11
  },
  {
   "name": "Done",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Bodies",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/Bodies.java",
   "line": 13,
   "lines": 11
  },
  {
   "name": "Words",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Bodies",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/Bodies.java",
   "line": 15,
   "lines": 11
  },
  {
   "name": "Answer",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Bodies",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/Bodies.java",
   "line": 17,
   "lines": 11
  },
  {
   "name": "PaceBody",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Bodies",
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "pace",
     "type": "Pace",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/api/Bodies.java",
   "line": 20,
   "lines": 11
  },
  {
   "name": "CameBack",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Bodies",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/Bodies.java",
   "line": 22,
   "lines": 11
  },
  {
   "name": "Files",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Bodies",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/Bodies.java",
   "line": 24,
   "lines": 11
  },
  {
   "name": "DocsApi",
   "pkg": "api",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/DocsApi.java",
   "line": 19,
   "lines": 20
  },
  {
   "name": "HostFilter",
   "pkg": "api",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": "OncePerRequestFilter (library)",
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/HostFilter.java",
   "line": 27,
   "lines": 50
  },
  {
   "name": "BodyKept",
   "pkg": "api",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": "HostFilter",
   "implements": [],
   "extends": "HttpServletRequestWrapper (library)",
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/HostFilter.java",
   "line": 62,
   "lines": 50
  },
  {
   "name": "InstanceApi",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "instances",
     "type": "Instances",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/api/InstanceApi.java",
   "line": 29,
   "lines": 55
  },
  {
   "name": "ObserveApi",
   "pkg": "api",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "instances",
     "type": "Instances",
     "many": false
    },
    {
     "name": "files",
     "type": "EngineFiles",
     "many": false
    },
    {
     "name": "model",
     "type": "ModelClient",
     "many": false
    },
    {
     "name": "events",
     "type": "Events",
     "many": false
    },
    {
     "name": "telemetry",
     "type": "Telemetry",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/api/ObserveApi.java",
   "line": 25,
   "lines": 43
  },
  {
   "name": "ProblemHandler",
   "pkg": "api",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/ProblemHandler.java",
   "line": 12,
   "lines": 28
  },
  {
   "name": "ProblemValve",
   "pkg": "api",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": "ErrorReportValve (library)",
   "holds": [],
   "file": "java/src/main/java/dry/lane/api/ProblemValve.java",
   "line": 14,
   "lines": 23
  },
  {
   "name": "TraceFilter",
   "pkg": "api",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": "OncePerRequestFilter (library)",
   "holds": [
    {
     "type": "Telemetry",
     "name": "telemetry",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/api/TraceFilter.java",
   "line": 29,
   "lines": 38
  },
  {
   "name": "Api",
   "pkg": "domain",
   "form": "enum",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Api.java",
   "line": 7,
   "lines": 21
  },
  {
   "name": "Call",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Call.java",
   "line": 7,
   "lines": 1
  },
  {
   "name": "Card",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Card.java",
   "line": 9,
   "lines": 26
  },
  {
   "name": "Takes",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Card",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Card.java",
   "line": 12,
   "lines": 26
  },
  {
   "name": "Doing",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "state",
     "type": "State",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Doing.java",
   "line": 6,
   "lines": 8
  },
  {
   "name": "State",
   "pkg": "domain",
   "form": "enum",
   "kind": "implementation",
   "sealed": false,
   "parent": "Doing",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Doing.java",
   "line": 8,
   "lines": 8
  },
  {
   "name": "Endpoint",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "api",
     "type": "Api",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Endpoint.java",
   "line": 9,
   "lines": 2
  },
  {
   "name": "Engine",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "mcp",
     "type": "Server",
     "many": true
    },
    {
     "name": "phases",
     "type": "Phase",
     "many": true
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Engine.java",
   "line": 6,
   "lines": 2
  },
  {
   "name": "Growing",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Growing.java",
   "line": 6,
   "lines": 1
  },
  {
   "name": "Heard",
   "pkg": "domain",
   "form": "interface",
   "kind": "interface",
   "sealed": true,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Heard.java",
   "line": 21,
   "lines": 36
  },
  {
   "name": "Said",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Heard",
   "implements": [
    "Heard"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Heard.java",
   "line": 37,
   "lines": 36
  },
  {
   "name": "Replied",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Heard",
   "implements": [
    "Heard"
   ],
   "extends": null,
   "holds": [
    {
     "name": "calls",
     "type": "Call",
     "many": true
    },
    {
     "name": "used",
     "type": "Used",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Heard.java",
   "line": 40,
   "lines": 36
  },
  {
   "name": "Allowed",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Heard",
   "implements": [
    "Heard"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Heard.java",
   "line": 43,
   "lines": 36
  },
  {
   "name": "CameBack",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Heard",
   "implements": [
    "Heard"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Heard.java",
   "line": 46,
   "lines": 36
  },
  {
   "name": "Shorten",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Heard",
   "implements": [
    "Heard"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Heard.java",
   "line": 49,
   "lines": 36
  },
  {
   "name": "Stopped",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Heard",
   "implements": [
    "Heard"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Heard.java",
   "line": 52,
   "lines": 36
  },
  {
   "name": "Json",
   "pkg": "domain",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Json.java",
   "line": 10,
   "lines": 7
  },
  {
   "name": "Message",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "calls",
     "type": "Call",
     "many": true
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Message.java",
   "line": 7,
   "lines": 3
  },
  {
   "name": "Mode",
   "pkg": "domain",
   "form": "enum",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Mode.java",
   "line": 6,
   "lines": 5
  },
  {
   "name": "Moment",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "heard",
     "type": "Heard",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Moment.java",
   "line": 5,
   "lines": 2
  },
  {
   "name": "MomentShown",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "moment",
     "type": "Moment",
     "many": false
    },
    {
     "name": "runBefore",
     "type": "Run",
     "many": false
    },
    {
     "name": "runAfter",
     "type": "Run",
     "many": false
    },
    {
     "name": "asked",
     "type": "Prompt",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/MomentShown.java",
   "line": 6,
   "lines": 1
  },
  {
   "name": "Pace",
   "pkg": "domain",
   "form": "enum",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Pace.java",
   "line": 6,
   "lines": 5
  },
  {
   "name": "Parts",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Parts.java",
   "line": 4,
   "lines": 1
  },
  {
   "name": "Phase",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "response",
     "type": "Response",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Phase.java",
   "line": 7,
   "lines": 8
  },
  {
   "name": "Response",
   "pkg": "domain",
   "form": "enum",
   "kind": "implementation",
   "sealed": false,
   "parent": "Phase",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Phase.java",
   "line": 10,
   "lines": 8
  },
  {
   "name": "Problem",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Problem.java",
   "line": 4,
   "lines": 1
  },
  {
   "name": "Prompt",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "messages",
     "type": "Message",
     "many": true
    },
    {
     "name": "tools",
     "type": "Card",
     "many": true
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Prompt.java",
   "line": 7,
   "lines": 1
  },
  {
   "name": "Run",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "turns",
     "type": "Turn",
     "many": true
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Run.java",
   "line": 13,
   "lines": 42
  },
  {
   "name": "Server",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Server.java",
   "line": 10,
   "lines": 4
  },
  {
   "name": "Shown",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "instance",
     "type": "Summary",
     "many": false
    },
    {
     "name": "run",
     "type": "Run",
     "many": false
    },
    {
     "name": "growing",
     "type": "Growing",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Shown.java",
   "line": 4,
   "lines": 1
  },
  {
   "name": "Span",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "kind",
     "type": "Kind",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Span.java",
   "line": 8,
   "lines": 8
  },
  {
   "name": "Kind",
   "pkg": "domain",
   "form": "enum",
   "kind": "implementation",
   "sealed": false,
   "parent": "Span",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Span.java",
   "line": 11,
   "lines": 8
  },
  {
   "name": "Summary",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "mode",
     "type": "Mode",
     "many": false
    },
    {
     "name": "pace",
     "type": "Pace",
     "many": false
    },
    {
     "name": "doing",
     "type": "Doing",
     "many": false
    },
    {
     "name": "asks",
     "type": "Call",
     "many": false
    },
    {
     "name": "used",
     "type": "Used",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Summary.java",
   "line": 6,
   "lines": 3
  },
  {
   "name": "Trace",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Trace.java",
   "line": 5,
   "lines": 1
  },
  {
   "name": "Turn",
   "pkg": "domain",
   "form": "interface",
   "kind": "interface",
   "sealed": true,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Turn.java",
   "line": 22,
   "lines": 31
  },
  {
   "name": "Person",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Turn",
   "implements": [
    "Turn"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Turn.java",
   "line": 37,
   "lines": 31
  },
  {
   "name": "Model",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Turn",
   "implements": [
    "Turn"
   ],
   "extends": null,
   "holds": [
    {
     "name": "calls",
     "type": "Call",
     "many": true
    },
    {
     "name": "used",
     "type": "Used",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Turn.java",
   "line": 41,
   "lines": 31
  },
  {
   "name": "Tool",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Turn",
   "implements": [
    "Turn"
   ],
   "extends": null,
   "holds": [
    {
     "name": "call",
     "type": "Call",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Turn.java",
   "line": 45,
   "lines": 31
  },
  {
   "name": "Notes",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Turn",
   "implements": [
    "Turn"
   ],
   "extends": null,
   "holds": [
    {
     "name": "used",
     "type": "Used",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Turn.java",
   "line": 55,
   "lines": 31
  },
  {
   "name": "Used",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Used.java",
   "line": 4,
   "lines": 4
  },
  {
   "name": "Want",
   "pkg": "domain",
   "form": "interface",
   "kind": "interface",
   "sealed": true,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Want.java",
   "line": 7,
   "lines": 6
  },
  {
   "name": "Model",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Want",
   "implements": [
    "Want"
   ],
   "extends": null,
   "holds": [
    {
     "name": "prompt",
     "type": "Prompt",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Want.java",
   "line": 8,
   "lines": 6
  },
  {
   "name": "Person",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Want",
   "implements": [
    "Want"
   ],
   "extends": null,
   "holds": [
    {
     "name": "call",
     "type": "Call",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Want.java",
   "line": 10,
   "lines": 6
  },
  {
   "name": "Tool",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Want",
   "implements": [
    "Want"
   ],
   "extends": null,
   "holds": [
    {
     "name": "call",
     "type": "Call",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/domain/Want.java",
   "line": 12,
   "lines": 6
  },
  {
   "name": "Nothing",
   "pkg": "domain",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Want",
   "implements": [
    "Want"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/domain/Want.java",
   "line": 14,
   "lines": 6
  },
  {
   "name": "Agent",
   "pkg": "engine",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "engine",
     "type": "Engine",
     "many": false
    },
    {
     "name": "cards",
     "type": "Card",
     "many": true
    },
    {
     "name": "endpoint",
     "type": "Endpoint",
     "many": false
    },
    {
     "name": "parts",
     "type": "Parts",
     "many": false
    },
    {
     "name": "mode",
     "type": "Mode",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/engine/Agent.java",
   "line": 20,
   "lines": 250
  },
  {
   "name": "Waits",
   "pkg": "engine",
   "form": "enum",
   "kind": "implementation",
   "sealed": false,
   "parent": "Agent",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Agent.java",
   "line": 59,
   "lines": 250
  },
  {
   "name": "Artifacts",
   "pkg": "engine",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Artifacts.java",
   "line": 22,
   "lines": 110
  },
  {
   "name": "Written",
   "pkg": "engine",
   "form": "interface",
   "kind": "interface",
   "sealed": true,
   "parent": "Artifacts",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Artifacts.java",
   "line": 33,
   "lines": 110
  },
  {
   "name": "Plain",
   "pkg": "engine",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Written",
   "implements": [
    "Written"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Artifacts.java",
   "line": 34,
   "lines": 110
  },
  {
   "name": "Live",
   "pkg": "engine",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Written",
   "implements": [
    "Written"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Artifacts.java",
   "line": 36,
   "lines": 110
  },
  {
   "name": "Unknown",
   "pkg": "engine",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Written",
   "implements": [
    "Written"
   ],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Artifacts.java",
   "line": 38,
   "lines": 110
  },
  {
   "name": "Item",
   "pkg": "engine",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Artifacts",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Artifacts.java",
   "line": 77,
   "lines": 110
  },
  {
   "name": "EngineFiles",
   "pkg": "engine",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/EngineFiles.java",
   "line": 20,
   "lines": 278
  },
  {
   "name": "PhaseLine",
   "pkg": "engine",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "EngineFiles",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/EngineFiles.java",
   "line": 168,
   "lines": 278
  },
  {
   "name": "Phases",
   "pkg": "engine",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Phases.java",
   "line": 13,
   "lines": 75
  },
  {
   "name": "Prompts",
   "pkg": "engine",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Prompts.java",
   "line": 15,
   "lines": 97
  },
  {
   "name": "Refused",
   "pkg": "engine",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": "RuntimeException (library)",
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Refused.java",
   "line": 4,
   "lines": 5
  },
  {
   "name": "Served",
   "pkg": "engine",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/engine/Served.java",
   "line": 15,
   "lines": 63
  },
  {
   "name": "Part",
   "pkg": "engine",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Served",
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "server",
     "type": "Server",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/engine/Served.java",
   "line": 22,
   "lines": 63
  },
  {
   "name": "Events",
   "pkg": "host",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "Reader",
     "name": "readers",
     "many": true
    }
   ],
   "file": "java/src/main/java/dry/lane/host/Events.java",
   "line": 17,
   "lines": 58
  },
  {
   "name": "Event",
   "pkg": "host",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Events",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/host/Events.java",
   "line": 22,
   "lines": 58
  },
  {
   "name": "Reader",
   "pkg": "host",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Events",
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "queue",
     "type": "Event",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/host/Events.java",
   "line": 24,
   "lines": 58
  },
  {
   "name": "Instance",
   "pkg": "host",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "Saved",
     "name": "saved",
     "many": false
    },
    {
     "type": "Agent",
     "name": "engineAgent",
     "many": false
    },
    {
     "type": "Servers",
     "name": "servers",
     "many": false
    },
    {
     "type": "ModelClient",
     "name": "model",
     "many": false
    },
    {
     "type": "Telemetry",
     "name": "telemetry",
     "many": false
    },
    {
     "type": "Events",
     "name": "events",
     "many": false
    },
    {
     "type": "Run",
     "name": "run",
     "many": false
    },
    {
     "type": "Pace",
     "name": "pace",
     "many": false
    },
    {
     "type": "Growing",
     "name": "growing",
     "many": false
    },
    {
     "type": "Growing",
     "name": "unsent",
     "many": false
    },
    {
     "type": "MomentShown",
     "name": "moments",
     "many": true
    },
    {
     "type": "Want",
     "name": "job",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/host/Instance.java",
   "line": 45,
   "lines": 437
  },
  {
   "name": "Saved",
   "pkg": "host",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Instance",
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "mode",
     "type": "Mode",
     "many": false
    },
    {
     "name": "pace",
     "type": "Pace",
     "many": false
    },
    {
     "name": "run",
     "type": "Run",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/host/Instance.java",
   "line": 51,
   "lines": 437
  },
  {
   "name": "Instances",
   "pkg": "host",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "Engine",
     "name": "engines",
     "many": true
    },
    {
     "type": "EngineFiles",
     "name": "files",
     "many": false
    },
    {
     "type": "Endpoint",
     "name": "endpoint",
     "many": false
    },
    {
     "type": "Parts",
     "name": "parts",
     "many": false
    },
    {
     "type": "ModelClient",
     "name": "model",
     "many": false
    },
    {
     "type": "Telemetry",
     "name": "telemetry",
     "many": false
    },
    {
     "type": "Events",
     "name": "events",
     "many": false
    },
    {
     "type": "Instance",
     "name": "all",
     "many": true
    },
    {
     "type": "Counters",
     "name": "counters",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/host/Instances.java",
   "line": 25,
   "lines": 93
  },
  {
   "name": "Counters",
   "pkg": "host",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": "Instances",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/host/Instances.java",
   "line": 26,
   "lines": 93
  },
  {
   "name": "Rejected",
   "pkg": "host",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": "RuntimeException (library)",
   "holds": [],
   "file": "java/src/main/java/dry/lane/host/Rejected.java",
   "line": 4,
   "lines": 12
  },
  {
   "name": "Client",
   "pkg": "mcp",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "Program",
     "name": "program",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/mcp/Client.java",
   "line": 24,
   "lines": 130
  },
  {
   "name": "Program",
   "pkg": "mcp",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/mcp/Program.java",
   "line": 23,
   "lines": 85
  },
  {
   "name": "Result",
   "pkg": "mcp",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/mcp/Result.java",
   "line": 9,
   "lines": 12
  },
  {
   "name": "ServerFailed",
   "pkg": "mcp",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": "Exception (library)",
   "holds": [],
   "file": "java/src/main/java/dry/lane/mcp/ServerFailed.java",
   "line": 4,
   "lines": 5
  },
  {
   "name": "Servers",
   "pkg": "mcp",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "Server",
     "name": "declared",
     "many": true
    },
    {
     "type": "Kept",
     "name": "kept",
     "many": true
    }
   ],
   "file": "java/src/main/java/dry/lane/mcp/Servers.java",
   "line": 25,
   "lines": 120
  },
  {
   "name": "Kept",
   "pkg": "mcp",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": "Servers",
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "Program",
     "name": "program",
     "many": false
    },
    {
     "type": "Client",
     "name": "client",
     "many": false
    },
    {
     "type": "Tool",
     "name": "tools",
     "many": true
    }
   ],
   "file": "java/src/main/java/dry/lane/mcp/Servers.java",
   "line": 36,
   "lines": 120
  },
  {
   "name": "Tool",
   "pkg": "mcp",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/mcp/Tool.java",
   "line": 12,
   "lines": 44
  },
  {
   "name": "WireNames",
   "pkg": "mcp",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/mcp/WireNames.java",
   "line": 17,
   "lines": 26
  },
  {
   "name": "Apart",
   "pkg": "model",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "name": "messages",
     "type": "Message",
     "many": true
    }
   ],
   "file": "java/src/main/java/dry/lane/model/Apart.java",
   "line": 13,
   "lines": 15
  },
  {
   "name": "Arguments",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/model/Arguments.java",
   "line": 10,
   "lines": 15
  },
  {
   "name": "Chat",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [
    "ModelApi"
   ],
   "extends": null,
   "holds": [
    {
     "type": "Endpoint",
     "name": "endpoint",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/model/Chat.java",
   "line": 39,
   "lines": 131
  },
  {
   "name": "Assembling",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": "Chat",
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "Partial",
     "name": "calls",
     "many": true
    },
    {
     "type": "Used",
     "name": "used",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/model/Chat.java",
   "line": 141,
   "lines": 131
  },
  {
   "name": "Partial",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": "Chat",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/model/Chat.java",
   "line": 195,
   "lines": 131
  },
  {
   "name": "Command",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [
    "ModelApi"
   ],
   "extends": null,
   "holds": [
    {
     "type": "Endpoint",
     "name": "endpoint",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/model/Command.java",
   "line": 25,
   "lines": 67
  },
  {
   "name": "Growth",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "Growing",
     "name": "watcher",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/model/Growth.java",
   "line": 12,
   "lines": 22
  },
  {
   "name": "Key",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/model/Key.java",
   "line": 11,
   "lines": 20
  },
  {
   "name": "Messages",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [
    "ModelApi"
   ],
   "extends": null,
   "holds": [
    {
     "type": "Endpoint",
     "name": "endpoint",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/model/Messages.java",
   "line": 24,
   "lines": 152
  },
  {
   "name": "Block",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": "Messages",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/model/Messages.java",
   "line": 174,
   "lines": 152
  },
  {
   "name": "ModelApi",
   "pkg": "model",
   "form": "interface",
   "kind": "interface",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/model/ModelApi.java",
   "line": 14,
   "lines": 6
  },
  {
   "name": "ModelClient",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "Endpoint",
     "name": "endpoint",
     "many": false
    },
    {
     "type": "ModelApi",
     "name": "api",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/model/ModelClient.java",
   "line": 21,
   "lines": 47
  },
  {
   "name": "ModelFailed",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": "Exception (library)",
   "holds": [],
   "file": "java/src/main/java/dry/lane/model/ModelFailed.java",
   "line": 9,
   "lines": 29
  },
  {
   "name": "Responses",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [
    "ModelApi"
   ],
   "extends": null,
   "holds": [
    {
     "type": "Endpoint",
     "name": "endpoint",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/model/Responses.java",
   "line": 24,
   "lines": 80
  },
  {
   "name": "ServerSent",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/model/ServerSent.java",
   "line": 31,
   "lines": 109
  },
  {
   "name": "Reading",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": "ServerSent",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/model/ServerSent.java",
   "line": 91,
   "lines": 109
  },
  {
   "name": "Silence",
   "pkg": "model",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": "ServerSent",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/model/ServerSent.java",
   "line": 143,
   "lines": 109
  },
  {
   "name": "SpanStore",
   "pkg": "telemetry",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/telemetry/SpanStore.java",
   "line": 23,
   "lines": 46
  },
  {
   "name": "Telemetry",
   "pkg": "telemetry",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [
    {
     "type": "SpanStore",
     "name": "store",
     "many": false
    }
   ],
   "file": "java/src/main/java/dry/lane/telemetry/Telemetry.java",
   "line": 22,
   "lines": 20
  },
  {
   "name": "ArtifactTool",
   "pkg": "tools",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/tools/ArtifactTool.java",
   "line": 15,
   "lines": 59
  },
  {
   "name": "FileTools",
   "pkg": "tools",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/tools/FileTools.java",
   "line": 21,
   "lines": 94
  },
  {
   "name": "OwnGroup",
   "pkg": "tools",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/tools/OwnGroup.java",
   "line": 16,
   "lines": 20
  },
  {
   "name": "RunCommand",
   "pkg": "tools",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/tools/RunCommand.java",
   "line": 23,
   "lines": 60
  },
  {
   "name": "Tail",
   "pkg": "tools",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": "RunCommand",
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/tools/RunCommand.java",
   "line": 66,
   "lines": 60
  },
  {
   "name": "SafePath",
   "pkg": "tools",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/tools/SafePath.java",
   "line": 18,
   "lines": 48
  },
  {
   "name": "ToolResult",
   "pkg": "tools",
   "form": "record",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/tools/ToolResult.java",
   "line": 4,
   "lines": 4
  },
  {
   "name": "Tools",
   "pkg": "tools",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/tools/Tools.java",
   "line": 15,
   "lines": 55
  },
  {
   "name": "WorkFiles",
   "pkg": "tools",
   "form": "class",
   "kind": "implementation",
   "sealed": false,
   "parent": null,
   "implements": [],
   "extends": null,
   "holds": [],
   "file": "java/src/main/java/dry/lane/tools/WorkFiles.java",
   "line": 18,
   "lines": 34
  }
 ],
 "singletons": [
  {
   "name": "telemetry",
   "type": "Telemetry",
   "by": "@Bean"
  },
  {
   "name": "engineFiles",
   "type": "EngineFiles",
   "by": "@Bean"
  },
  {
   "name": "modelClient",
   "type": "ModelClient",
   "by": "@Bean"
  },
  {
   "name": "events",
   "type": "Events",
   "by": "@Bean"
  },
  {
   "name": "instances",
   "type": "Instances",
   "by": "@Bean"
  },
  {
   "name": "appConfig",
   "type": "AppConfig",
   "by": "Spring finds it"
  },
  {
   "name": "docsApi",
   "type": "DocsApi",
   "by": "Spring finds it"
  },
  {
   "name": "hostFilter",
   "type": "HostFilter",
   "by": "Spring finds it"
  },
  {
   "name": "instanceApi",
   "type": "InstanceApi",
   "by": "Spring finds it"
  },
  {
   "name": "observeApi",
   "type": "ObserveApi",
   "by": "Spring finds it"
  },
  {
   "name": "problemHandler",
   "type": "ProblemHandler",
   "by": "Spring finds it"
  },
  {
   "name": "traceFilter",
   "type": "TraceFilter",
   "by": "Spring finds it"
  }
 ]
};
