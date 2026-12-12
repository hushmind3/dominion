export default {
  "schema": "a4-screen/v1",
  "route": "settings/autonomy",
  "revision": "autonomy/1",
  "title": {"ko": "������ ������", "en": "Autonomy and permissions"},
  "runtime": ["autonomy", "language"],
  "locals": {
    "level": {"type": "number", "initial": {"expr": "runtime.autonomy"}},
    "saving": {"type": "bool", "initial": false},
    "error": {"type": "string", "initial": ""}
  },
  "body": {
    "id": "permissions", "atom": "screen", "style": {"padding": 16, "gap": 20},
    "children": [
      {
        "id": "level_card", "atom": "stack", "props": {"axis": "v", "spacing": 16},
        "style": {"padding": 20, "radius": 24, "fill": "raised", "full_width": true},
        "children": [
          {"id": "level_slider", "atom": "slider", "props": {
            "value": "local.level", "value_local": "level", "min": 0, "max": 2, "stops": [0, 1, 2], "disabled": "local.saving"
          }},
          {
            "id": "level_choices", "atom": "stack", "props": {"axis": "h", "spacing": 16}, "style": {"full_width": true},
            "children": [
              {"id": "minimum", "atom": "text", "props": {"content": {"ko": "������", "en": "Minimum"}}, "style": {"font": "label", "weight": 1, "tone": "local.level == 0 ? 'accent' : 'tertiary'"}, "events": {"tap": [{"action": "set_local", "name": "level", "value": 0, "when": "!local.saving"}]}},
              {"id": "middle", "atom": "text", "props": {"content": {"ko": "������", "en": "Middle"}}, "style": {"font": "label", "weight": 1, "tone": "local.level == 1 ? 'accent' : 'tertiary'"}, "events": {"tap": [{"action": "set_local", "name": "level", "value": 1, "when": "!local.saving"}]}},
              {"id": "maximum", "atom": "text", "props": {"content": {"ko": "������", "en": "Autonomous"}}, "style": {"font": "label", "weight": 1, "tone": "local.level == 2 ? 'accent' : 'tertiary'"}, "events": {"tap": [{"action": "set_local", "name": "level", "value": 2, "when": "!local.saving"}]}}
            ]
          },
          {"id": "minimum_title", "atom": "text", "when": "local.level == 0", "props": {"content": {"ko": "������ ������ ������������", "en": "Confirm before starting"}}, "style": {"font": "title"}},
          {"id": "middle_title", "atom": "text", "when": "local.level == 1", "props": {"content": {"ko": "��������� ������ ������������", "en": "Ask only when needed"}}, "style": {"font": "title"}},
          {"id": "maximum_title", "atom": "text", "when": "local.level == 2", "props": {"content": {"ko": "��������� ������������ ������������", "en": "Work proactively"}}, "style": {"font": "title"}},
          {"id": "minimum_detail", "atom": "text", "when": "local.level == 0", "props": {"content": {"ko": "��������� ��������� ������������ ������ ������ ������������.", "en": "Ask before starting a requested task."}}, "style": {"tone": "secondary"}},
          {"id": "middle_detail", "atom": "text", "when": "local.level == 1", "props": {"content": {"ko": "��������� ������ ��������� ������������. ������ ������, ������, ������ ��������� ��������� ������������.", "en": "Handle requested work. Ask for authentication, payments, or unclear decisions."}}, "style": {"tone": "secondary"}},
          {"id": "maximum_detail", "atom": "text", "when": "local.level == 2", "props": {"content": {"ko": "��������� ��������� ��������� ��������� ��������� ������ ������������. ��������� ��������� ��������� ������������.", "en": "Investigate what the goal needs and proceed. Ask only for required authentication and decisions."}}, "style": {"tone": "secondary"}},
          {
            "id": "apply", "atom": "button", "when": "local.level != runtime.autonomy",
            "props": {"disabled": "local.saving"},
            "children": [{"id": "apply_label", "atom": "text", "props": {"content": {"ko": "��������������� ������������", "en": "Apply to Dominion"}}}],
            "events": {"tap": [{"action": "system_action", "kind": "a4.autonomy.set", "params": {"level": {"expr": "local.level"}}, "busy_local": "saving", "error_local": "error"}]}
          },
          {"id": "applied", "atom": "text", "when": "local.level == runtime.autonomy && !local.saving", "props": {"content": {"ko": "���������", "en": "Applied"}}, "style": {"font": "label", "tone": "accent"}},
          {"id": "saving_indicator", "atom": "progress_spinner", "when": "local.saving"},
          {"id": "save_error", "atom": "text", "when": "local.error != ''", "props": {"content": {"ko": "��������� ������������ ������������. ������ ��������� ���������.", "en": "Could not save the setting. Please try again."}}, "style": {"tone": "danger"}}
        ]
      },
      {"id": "applies_next", "atom": "text", "props": {"content": {"ko": "��� ������������ ������������. ��������� ������ ��� ���������.", "en": "Applies to new requests. You can change this anytime."}}, "style": {"tone": "tertiary"}},
      {
        "id": "connections", "atom": "stack", "props": {"axis": "v", "spacing": 8},
        "style": {"padding": 20, "radius": 20, "fill": "raised", "full_width": true},
        "events": {"tap": [{"action": "push_screen", "params": {"route": "connections"}}]},
        "children": [
          {"id": "connections_title", "atom": "text", "props": {"content": {"ko": "��������� ��� ��� ���������", "en": "Connected apps and services"}}, "style": {"font": "title"}},
          {"id": "connections_detail", "atom": "text", "props": {"content": {"ko": "��� ��� ��������� ��������� ������ ������������.", "en": "Reuse accounts you have already connected."}}, "style": {"tone": "secondary"}}
        ]
      }
    ]
  }
};
