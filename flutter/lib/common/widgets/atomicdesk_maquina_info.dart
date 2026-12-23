import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:http/http.dart' as http;

import '../../common.dart';
import '../../models/platform_model.dart';

// Modal de informacoes da maquina (2026-12-23).
//
// Puxa de GET <api-server>/api/maquina/<id>, rota nossa fora do protocolo do
// RustDesk. Funciona nos dois modos do servidor: com o projeto_pnl junta o que
// o patrimonio sabe (codigo, descricao, setor, sala) ao que a maquina
// informou; sozinho, mostra so o que a maquina informou - que ja e bastante,
// porque e o proprio AtomicDesk quem coleta.
//
// Nao usa cache: quem abre isto quer o estado de agora, e a resposta e
// pequena.

String _mb(dynamic v) {
  final n = double.tryParse('${v ?? ''}');
  if (n == null || n <= 0) return '-';
  return '${(n / 1024).toStringAsFixed(1)} GB';
}

String _gb(dynamic v) {
  final n = double.tryParse('${v ?? ''}');
  if (n == null || n <= 0) return '-';
  return '${n.toStringAsFixed(0)} GB';
}

String _pct(dynamic v) {
  final n = double.tryParse('${v ?? ''}');
  if (n == null) return '-';
  return '${n.toStringAsFixed(0)}%';
}

String _texto(dynamic v) {
  final s = '${v ?? ''}'.trim();
  return s.isEmpty ? '-' : s;
}

String _quando(dynamic v) {
  if (v == null) return '-';
  final t = DateTime.tryParse('$v')?.toLocal();
  if (t == null) return '-';
  String d(int n) => n.toString().padLeft(2, '0');
  return '${d(t.day)}/${d(t.month)}/${t.year} ${d(t.hour)}:${d(t.minute)}';
}

Future<Map<String, dynamic>> _buscar(String id) async {
  final base = await bind.mainGetApiServer();
  if (base.isEmpty) {
    throw translate('No API server configured');
  }
  final resp = await http.get(
    Uri.parse('$base/api/maquina/$id'),
    headers: getHttpHeaders(),
  );
  final corpo = jsonDecode(utf8.decode(resp.bodyBytes));
  if (corpo is Map && corpo['error'] != null) {
    throw '${corpo['error']}';
  }
  if (resp.statusCode != 200) {
    throw 'HTTP ${resp.statusCode}';
  }
  return Map<String, dynamic>.from(corpo as Map);
}

Widget _linha(BuildContext context, String rotulo, String valor) {
  return Padding(
    padding: const EdgeInsets.symmetric(vertical: 3),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SizedBox(
          width: 150,
          child: Text(
            rotulo,
            style: TextStyle(
              fontSize: 12.5,
              color: Theme.of(context).textTheme.bodySmall?.color,
            ),
          ),
        ),
        Expanded(
          child: SelectableText(
            valor,
            style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w500),
          ),
        ),
      ],
    ),
  );
}

Widget _secao(BuildContext context, String titulo) {
  return Padding(
    padding: const EdgeInsets.only(top: 14, bottom: 4),
    child: Text(
      titulo,
      style: TextStyle(
        fontSize: 11.5,
        fontWeight: FontWeight.w700,
        letterSpacing: 0.5,
        color: Theme.of(context).colorScheme.primary,
      ),
    ),
  );
}

void mostrarInfoMaquina(String id) async {
  gFFI.dialogManager.show((setState, close, context) {
    return CustomAlertDialog(
      title: Row(
        children: [
          const Icon(Icons.computer_rounded, size: 20),
          const SizedBox(width: 8),
          Text(translate('Machine information')),
        ],
      ),
      content: SizedBox(
        width: 460,
        child: FutureBuilder<Map<String, dynamic>>(
          future: _buscar(id),
          builder: (ctx, snap) {
            if (snap.connectionState != ConnectionState.done) {
              return const SizedBox(
                height: 120,
                child: Center(child: CircularProgressIndicator()),
              );
            }
            if (snap.hasError) {
              return SizedBox(
                height: 120,
                child: Center(
                  child: Text(
                    '${snap.error}',
                    textAlign: TextAlign.center,
                    style: const TextStyle(color: Colors.redAccent),
                  ),
                ),
              );
            }
            final d = snap.data ?? {};
            final p = d['patrimonio'];
            final filhos = <Widget>[];

            if (p is Map) {
              filhos.add(_secao(ctx, translate('Asset').toUpperCase()));
              filhos.add(_linha(ctx, translate('Code'), _texto(p['codigo'])));
              filhos.add(_linha(ctx, translate('Description'), _texto(p['descricao'])));
              if ('${p['identifica'] ?? ''}'.trim().isNotEmpty) {
                filhos.add(_linha(ctx, translate('Short description'),
                    '${p['identifica']}'.toUpperCase()));
              }
              filhos.add(_linha(ctx, translate('Sector'), _texto(p['setor'])));
              filhos.add(_linha(ctx, translate('Location'), _texto(p['localidade'])));
              if ('${p['nr_patrimonio'] ?? ''}'.trim().isNotEmpty) {
                filhos.add(_linha(ctx, translate('Asset number'), '${p['nr_patrimonio']}'));
              }
            }

            filhos.add(_secao(ctx, translate('Machine').toUpperCase()));
            filhos.add(_linha(ctx, 'AtomicDesk ID', _texto(d['id'])));
            filhos.add(_linha(ctx, translate('Hostname'), _texto(d['hostname'])));
            filhos.add(_linha(ctx, translate('Logged in user'), _texto(d['usuario_logado'])));
            filhos.add(_linha(ctx, translate('Operating system'), _texto(d['sistema_operacional'])));
            filhos.add(_linha(ctx, translate('Manufacturer'),
                '${_texto(d['fabricante'])} ${'${d['modelo'] ?? ''}'.trim()}'.trim()));
            filhos.add(_linha(ctx, translate('Serial number'), _texto(d['numero_serie'])));

            filhos.add(_secao(ctx, translate('Hardware').toUpperCase()));
            filhos.add(_linha(ctx, 'CPU', _texto(d['cpu'])));
            filhos.add(_linha(
                ctx,
                translate('Memory'),
                '${_mb(d['memoria_total_mb'])}'
                '${d['memoria_uso_pct'] != null ? ' · ${_pct(d['memoria_uso_pct'])} ${translate('in use')}' : ''}'));
            filhos.add(_linha(
                ctx,
                translate('Disk'),
                '${_gb(d['disco_total_gb'])}'
                '${d['disco_uso_pct'] != null ? ' · ${_pct(d['disco_uso_pct'])} ${translate('in use')}' : ''}'));

            filhos.add(_secao(ctx, translate('Network').toUpperCase()));
            filhos.add(_linha(ctx, 'IP', _texto(d['ip_address'])));
            filhos.add(_linha(ctx, 'MAC', _texto(d['mac'])));

            filhos.add(_secao(ctx, translate('Collection').toUpperCase()));
            filhos.add(_linha(ctx, translate('Last contact'), _quando(d['ultimo_contato'])));

            return SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: filhos,
              ),
            );
          },
        ),
      ),
      actions: [dialogButton('Close', onPressed: close, isOutline: true)],
      onCancel: close,
    );
  });
}
