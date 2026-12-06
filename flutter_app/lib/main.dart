import 'package:flutter/material.dart';

import 'screens/chat_screen.dart';
import 'screens/handwriting_screen.dart';
import 'screens/hardware_screen.dart';
import 'screens/tools_screen.dart';
import 'services/backend.dart';
import 'state/app_state.dart';
import 'theme/app_theme.dart';
import 'widgets/common.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final service = await InkflowService.detect();
  final state = AppState(service: service);
  await state.loadHardware();
  runApp(InkflowApp(state: state));
}

class InkflowApp extends StatelessWidget {
  const InkflowApp({super.key, required this.state});

  final AppState state;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        return MaterialApp(
          title: 'Inkflow',
          debugShowCheckedModeBanner: false,
          theme: AppTheme.light,
          darkTheme: AppTheme.dark,
          themeMode: state.themeMode,
          home: HomeShell(state: state),
        );
      },
    );
  }
}

class HomeShell extends StatefulWidget {
  const HomeShell({super.key, required this.state});

  final AppState state;

  @override
  State<HomeShell> createState() => _HomeShellState();
}

class _HomeShellState extends State<HomeShell> {
  int _index = 0;

  static const List<String> _titles = <String>[
    'AI Agent Chat',
    'Hardware & Models',
    'Handwriting Studio',
    'PDF / Docx / Pptx Tools',
  ];

  List<Widget> get _screens => <Widget>[
    ChatScreen(state: widget.state),
    HardwareScreen(state: widget.state),
    HandwritingScreen(state: widget.state),
    ToolsScreen(state: widget.state),
  ];

  @override
  Widget build(BuildContext context) {
    final isWide = MediaQuery.sizeOf(context).width >= 900;
    const destinations = <NavigationDestination>[
      NavigationDestination(
        icon: Icon(Icons.chat_outlined),
        selectedIcon: Icon(Icons.chat_outlined),
        label: 'Agent',
      ),
      NavigationDestination(
        icon: Icon(Icons.memory_outlined),
        selectedIcon: Icon(Icons.memory_outlined),
        label: 'Models',
      ),
      NavigationDestination(
        icon: Icon(Icons.edit_outlined),
        selectedIcon: Icon(Icons.edit_outlined),
        label: 'Handwriting',
      ),
      NavigationDestination(
        icon: Icon(Icons.folder_outlined),
        selectedIcon: Icon(Icons.folder_outlined),
        label: 'Tools',
      ),
    ];
    const railDestinations = <NavigationRailDestination>[
      NavigationRailDestination(
        icon: Icon(Icons.chat_outlined),
        selectedIcon: Icon(Icons.chat_outlined),
        label: Text('Agent'),
      ),
      NavigationRailDestination(
        icon: Icon(Icons.memory_outlined),
        selectedIcon: Icon(Icons.memory_outlined),
        label: Text('Models'),
      ),
      NavigationRailDestination(
        icon: Icon(Icons.edit_outlined),
        selectedIcon: Icon(Icons.edit_outlined),
        label: Text('Handwriting'),
      ),
      NavigationRailDestination(
        icon: Icon(Icons.folder_outlined),
        selectedIcon: Icon(Icons.folder_outlined),
        label: Text('Tools'),
      ),
    ];

    final appBar = AppBar(
      title: Text(_titles[_index]),
      actions: <Widget>[
        Padding(
          padding: const EdgeInsets.only(right: 8),
          child: SourceBadge(
            label: widget.state.service.source.label,
            isDemo: widget.state.service.isDemo,
          ),
        ),
        IconButton(
          onPressed: widget.state.toggleTheme,
          icon: Icon(
            Theme.of(context).brightness == Brightness.dark
                ? Icons.light_mode_outlined
                : Icons.dark_mode_outlined,
          ),
          tooltip: 'Mavzuni almashtirish',
        ),
      ],
    );

    if (isWide) {
      return Scaffold(
        appBar: appBar,
        body: Row(
          children: <Widget>[
            NavigationRail(
              selectedIndex: _index,
              onDestinationSelected: (i) => setState(() => _index = i),
              labelType: NavigationRailLabelType.all,
              destinations: railDestinations,
            ),
            const VerticalDivider(width: 1),
            Expanded(child: _screens[_index]),
          ],
        ),
      );
    }

    return Scaffold(
      appBar: appBar,
      body: _screens[_index],
      bottomNavigationBar: NavigationBar(
        selectedIndex: _index,
        onDestinationSelected: (i) => setState(() => _index = i),
        destinations: destinations,
      ),
    );
  }
}
