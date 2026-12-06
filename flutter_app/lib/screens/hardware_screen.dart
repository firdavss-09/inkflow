import 'package:flutter/material.dart';

import '../models/models.dart';
import '../services/backend.dart';
import '../state/app_state.dart';
import '../widgets/common.dart';

/// Screen 2 — Hardware & Model Manager.
///
/// Shows detected RAM/CPU/tier from the Rust core and the two local GGUF
/// models. Heavy models are LOCKED on weak devices with the exact spec
/// message; on CloudOnly devices everything local is locked.
class HardwareScreen extends StatelessWidget {
  const HardwareScreen({super.key, required this.state});

  final AppState state;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final hw = state.hardware;
        return ListView(
          padding: const EdgeInsets.all(16),
          children: <Widget>[
            if (state.hardwareLoading)
              const LinearProgressIndicator()
            else if (hw == null)
              SectionCard(
                icon: Icons.memory_outlined,
                title: 'Qurilma',
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text(
                      state.hardwareError ??
                          'Qurilma aniqlanmadi. Rust core ulanmagan.',
                    ),
                    const SizedBox(height: 12),
                    OutlinedButton.icon(
                      onPressed: state.loadHardware,
                      icon: const Icon(Icons.refresh_outlined, size: 18),
                      label: const Text('Qayta tekshirish'),
                    ),
                  ],
                ),
              )
            else ...<Widget>[
              SectionCard(
                icon: Icons.memory_outlined,
                title: 'Qurilma',
                trailing: SourceBadge(
                  label: state.service.source.label,
                  isDemo: state.service.isDemo,
                ),
                child: Column(
                  children: <Widget>[
                    StatRow(
                      label: 'RAM (jami)',
                      value: '${hw.ramTotalGb.toStringAsFixed(1)} GB',
                    ),
                    StatRow(
                      label: 'RAM (bo‘sh)',
                      value: hw.ramAvailableGb != null
                          ? '${hw.ramAvailableGb!.toStringAsFixed(1)} GB'
                          : '—',
                    ),
                    StatRow(
                      label: 'CPU yadrolar',
                      value: hw.cpuCores.toString(),
                    ),
                    StatRow(label: 'CPU', value: hw.cpuModel ?? '—'),
                    StatRow(label: 'Tier', value: hw.tier.label),
                    const SizedBox(height: 8),
                    Align(
                      alignment: Alignment.centerLeft,
                      child: Text(
                        hw.tier.description,
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 16),
              if (hw.tier == Tier.cloudOnly)
                Container(
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    border: Border.all(
                      color: Theme.of(context).colorScheme.error,
                    ),
                    borderRadius: BorderRadius.circular(8),
                  ),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Icon(
                        Icons.lock_outlined,
                        size: 18,
                        color: Theme.of(context).colorScheme.error,
                      ),
                      const SizedBox(width: 8),
                      const Expanded(child: Text(cloudOnlyMessage)),
                    ],
                  ),
                ),
              if (hw.tier == Tier.cloudOnly) const SizedBox(height: 16),
              SectionCard(
                icon: Icons.storage_outlined,
                title: 'Lokal modellar (llama.cpp + GGUF Q4_K_M)',
                child: Column(
                  children: localModels.map((model) {
                    final unlocked = model.unlockedFor(hw.tier);
                    final selected = state.selectedModelId == model.id;
                    return Container(
                      margin: const EdgeInsets.only(bottom: 8),
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(
                        border: Border.all(
                          color: selected
                              ? Theme.of(context).colorScheme.primary
                              : Theme.of(context).dividerColor,
                        ),
                        borderRadius: BorderRadius.circular(8),
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Row(
                            children: <Widget>[
                              Icon(
                                unlocked
                                    ? Icons.check_circle_outlined
                                    : Icons.lock_outlined,
                                size: 18,
                                color: unlocked
                                    ? Colors.green.shade700
                                    : Theme.of(context)
                                          .textTheme
                                          .bodySmall
                                          ?.color,
                              ),
                              const SizedBox(width: 8),
                              Expanded(child: MonoText(model.fileName)),
                              MonoText(model.sizeLabel),
                            ],
                          ),
                          const SizedBox(height: 8),
                          MonoText(model.llamaFlags, fontSize: 12),
                          const SizedBox(height: 4),
                          Text(
                            'Minimal tier: ${model.minTier.label}',
                            style: Theme.of(context).textTheme.bodySmall,
                          ),
                          if (!unlocked) ...<Widget>[
                            const SizedBox(height: 8),
                            Text(
                              hw.tier == Tier.cloudOnly
                                  ? cloudOnlyMessage
                                  : 'Bu model ${hw.tier.label} tier uchun '
                                        'qulflangan. ${model.minTier.label} '
                                        'tier kerak.',
                              style: Theme.of(context).textTheme.bodySmall,
                            ),
                          ] else ...<Widget>[
                            const SizedBox(height: 8),
                            OutlinedButton(
                              onPressed: () => state.selectModel(model.id),
                              child: Text(selected ? 'Tanlangan' : 'Tanlash'),
                            ),
                          ],
                        ],
                      ),
                    );
                  }).toList(),
                ),
              ),
              const SizedBox(height: 16),
              Text(
                'Standart: llama.cpp + GGUF Q4_K_M + KV-Cache q8_0 '
                '(-ctk q8_0 -ctv q8_0) + mmap. Boshqa formatlar '
                'ishlatilmaydi.',
                style: Theme.of(context).textTheme.bodySmall,
              ),
            ],
          ],
        );
      },
    );
  }
}
