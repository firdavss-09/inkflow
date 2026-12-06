import 'package:flutter/material.dart';

import '../models/models.dart';
import '../state/app_state.dart';
import '../widgets/common.dart';

/// Screen 1 — AI Agent Chat.
///
/// Mode switch (Verbatim / Grounded Summary), backend switch
/// (Local llama.cpp / Cloud API key) and the live tool-call progress list.
class ChatScreen extends StatefulWidget {
  const ChatScreen({super.key, required this.state});

  final AppState state;

  @override
  State<ChatScreen> createState() => _ChatScreenState();
}

class _ChatScreenState extends State<ChatScreen> {
  final TextEditingController _inputController = TextEditingController();
  final TextEditingController _apiKeyController = TextEditingController();
  final TextEditingController _endpointController = TextEditingController();

  @override
  void initState() {
    super.initState();
    _apiKeyController.text = widget.state.apiKey;
    _endpointController.text = widget.state.localEndpoint;
  }

  @override
  void dispose() {
    _inputController.dispose();
    _apiKeyController.dispose();
    _endpointController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final state = widget.state;
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        return ListView(
          padding: const EdgeInsets.all(16),
          children: <Widget>[
            SectionCard(
              icon: Icons.tune_outlined,
              title: 'Agent sozlamalari',
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  const Text('Yozish rejimi'),
                  const SizedBox(height: 8),
                  SegmentedButton<AgentMode>(
                    segments: AgentMode.values
                        .map(
                          (m) => ButtonSegment<AgentMode>(
                            value: m,
                            label: Text(m.label),
                          ),
                        )
                        .toList(),
                    selected: <AgentMode>{state.mode},
                    onSelectionChanged: (selection) {
                      state.setMode(selection.first);
                    },
                  ),
                  const SizedBox(height: 8),
                  Text(
                    state.mode.description,
                    style: Theme.of(context).textTheme.bodySmall,
                  ),
                  const SizedBox(height: 16),
                  const Text('Backend'),
                  const SizedBox(height: 8),
                  SegmentedButton<BackendKind>(
                    segments: BackendKind.values
                        .map(
                          (b) => ButtonSegment<BackendKind>(
                            value: b,
                            label: Text(b.label),
                          ),
                        )
                        .toList(),
                    selected: <BackendKind>{state.backendKind},
                    onSelectionChanged: (selection) {
                      state.setBackendKind(selection.first);
                    },
                  ),
                  const SizedBox(height: 12),
                  if (state.backendKind == BackendKind.cloud)
                    TextField(
                      controller: _apiKeyController,
                      obscureText: true,
                      decoration: const InputDecoration(
                        labelText:
                            'Cloud API kaliti (Gemini / OpenAI / '
                            'OpenRouter)',
                        hintText: 'sk-...',
                      ),
                      onChanged: state.setApiKey,
                    )
                  else
                    TextField(
                      controller: _endpointController,
                      decoration: const InputDecoration(
                        labelText: 'llama.cpp endpoint',
                        hintText: 'http://127.0.0.1:8080',
                      ),
                      onChanged: state.setLocalEndpoint,
                    ),
                ],
              ),
            ),
            const SizedBox(height: 16),
            SectionCard(
              icon: Icons.list_alt_outlined,
              title: 'Tool-call progress',
              trailing: state.agentRunning
                  ? const SizedBox(
                      width: 16,
                      height: 16,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    )
                  : null,
              child: Column(
                children: state.steps.map((step) {
                  final (IconData icon, Color? color) = switch (step.status) {
                    ToolStepStatus.pending => (
                      Icons.circle_outlined,
                      Theme.of(context).textTheme.bodySmall?.color,
                    ),
                    ToolStepStatus.running => (
                      Icons.autorenew_outlined,
                      Theme.of(context).colorScheme.primary,
                    ),
                    ToolStepStatus.done => (
                      Icons.check_circle_outlined,
                      Colors.green.shade700,
                    ),
                    ToolStepStatus.failed => (
                      Icons.error_outlined,
                      Colors.red.shade700,
                    ),
                  };
                  return Padding(
                    padding: const EdgeInsets.symmetric(vertical: 3),
                    child: Row(
                      children: <Widget>[
                        Icon(icon, size: 16, color: color),
                        const SizedBox(width: 8),
                        MonoText(step.label),
                        const Spacer(),
                        Text(
                          step.status.name,
                          style: Theme.of(context).textTheme.bodySmall,
                        ),
                      ],
                    ),
                  );
                }).toList(),
              ),
            ),
            const SizedBox(height: 16),
            ...state.messages.map(
              (m) => Align(
                alignment: m.isUser
                    ? Alignment.centerRight
                    : Alignment.centerLeft,
                child: Container(
                  constraints: const BoxConstraints(maxWidth: 480),
                  margin: const EdgeInsets.only(bottom: 8),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 12,
                    vertical: 10,
                  ),
                  decoration: BoxDecoration(
                    color: m.isUser
                        ? Theme.of(context).colorScheme.primary
                        : Theme.of(context).colorScheme.surfaceContainerHighest,
                    border: m.isUser
                        ? null
                        : Border.all(color: Theme.of(context).dividerColor),
                    borderRadius: BorderRadius.circular(8),
                  ),
                  child: Text(
                    m.text,
                    style: TextStyle(
                      color: m.isUser
                          ? Colors.white
                          : Theme.of(context).textTheme.bodyMedium?.color,
                    ),
                  ),
                ),
              ),
            ),
            const SizedBox(height: 8),
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Expanded(
                  child: TextField(
                    controller: _inputController,
                    minLines: 1,
                    maxLines: 4,
                    decoration: const InputDecoration(
                      hintText:
                          'Buyruq yozing: masalan, 14–18 sahifalarni '
                          'daftarga yoz, referat va taqdimot tayyorla',
                    ),
                    onSubmitted: (_) => _send(),
                  ),
                ),
                const SizedBox(width: 8),
                IconButton.filled(
                  onPressed: state.agentRunning ? null : _send,
                  icon: const Icon(Icons.send_outlined, size: 20),
                  tooltip: 'Yuborish',
                ),
              ],
            ),
          ],
        );
      },
    );
  }

  void _send() {
    final text = _inputController.text;
    _inputController.clear();
    widget.state.sendPrompt(text);
  }
}
