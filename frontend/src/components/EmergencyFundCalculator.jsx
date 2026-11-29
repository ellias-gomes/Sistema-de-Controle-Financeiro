import React, { useState, useEffect } from 'react';
import {
  ShieldCheck,
  ShieldAlert,
  Clock,
  CheckCircle2,
  AlertTriangle,
} from 'lucide-react';
import { formatCurrency } from '../utils/formatters';
import { api } from '../api';

export default function EmergencyFundCalculator() {
  const [lookbackMonths, setLookbackMonths] = useState(3);
  const [annualRate, setAnnualRate] = useState(4.5);
  const [customAssets, setCustomAssets] = useState('');
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState(null);
  const [useCustomAssets, setUseCustomAssets] = useState(false);

  const loadData = async () => {
    setLoading(true);
    setError(null);
    try {
      const parsedAssets =
        useCustomAssets && customAssets !== '' ? parseFloat(customAssets) : null;
      const res = await api.getEmergencyFundOverview({
        lookbackMonths,
        annualRate,
        customLiquidAssets: parsedAssets,
      });
      setData(res);
      if (!useCustomAssets && res.current_liquid_assets !== undefined) {
        setCustomAssets(String(res.current_liquid_assets));
      }
    } catch (err) {
      console.error('Erro ao calcular reserva:', err);
      setError(err.message || 'Falha ao calcular reserva de emergência.');
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadData();
  }, [lookbackMonths, annualRate, useCustomAssets]);

  const handleApplyCustomAssets = (e) => {
    e.preventDefault();
    loadData();
  };

  const getStatusBadge = (monthsCovered) => {
    if (monthsCovered >= 12) {
      return {
        label: 'FORTALEZA ≥ 12M',
        stamp: 'border-ledger/40 bg-ledger-soft text-ledger',
        icon: ShieldCheck,
        desc: 'Seu patrimônio cobre mais de 1 ano de custos essenciais sem dependência de nova renda.',
      };
    }
    if (monthsCovered >= 6) {
      return {
        label: 'PADRÃO OURO ≥ 6M',
        stamp: 'border-ledger/40 bg-ledger-soft text-ledger',
        icon: ShieldCheck,
        desc: 'Cobertura sólida dentro do benchmark clássico de 6 meses para imprevistos.',
      };
    }
    if (monthsCovered >= 3) {
      return {
        label: 'ESTABILIDADE BÁSICA ≥ 3M',
        stamp: 'border-warn/40 bg-warn-soft text-warn',
        icon: Clock,
        desc: 'Você suporta 3 meses de despesas essenciais; expandir para 6 meses eleva a margem de segurança.',
      };
    }
    return {
      label: 'ABAIXO DO MÍNIMO < 3M',
      stamp: 'border-danger/40 bg-danger-soft text-danger',
      icon: ShieldAlert,
      desc: 'Seu saldo líquido atual cobre menos de 3 meses de despesas essenciais.',
    };
  };

  const status = data ? getStatusBadge(data.months_covered_essential) : null;
  const StatusIcon = status?.icon || ShieldCheck;

  return (
    <div className="space-y-5">
      {error && (
        <div className="border border-danger/40 bg-danger-soft text-danger rounded-md px-4 py-3 text-xs flex items-center gap-2">
          <AlertTriangle className="w-4 h-4 flex-shrink-0" />
          <span>{error}</span>
        </div>
      )}

      {/* 3-Cell Parameter Strip */}
      <div className="ledger-strip grid grid-cols-1 md:grid-cols-3">
        {/* Lookback selection */}
        <div className="p-4 sm:p-5 border-b md:border-b-0 md:border-r border-line">
          <div className="flex items-center justify-between mb-2">
            <span className="ledger-label">BASE DE DESPESAS</span>
            <span className="font-mono text-[10px] text-ink-muted">{lookbackMonths} MESES</span>
          </div>
          <select
            value={lookbackMonths}
            onChange={(e) => setLookbackMonths(Number(e.target.value))}
            className="ledger-input w-full"
          >
            <option value={1}>Último mês disponível</option>
            <option value={3}>Média dos últimos 3 meses (Recomendado)</option>
            <option value={6}>Média dos últimos 6 meses</option>
            <option value={12}>Média dos últimos 12 meses (Ano)</option>
          </select>
        </div>

        {/* Inflation rate */}
        <div className="p-4 sm:p-5 border-b md:border-b-0 md:border-r border-line">
          <div className="flex items-center justify-between mb-2">
            <span className="ledger-label">INFLAÇÃO ANUAL PROJETADA</span>
            <span className="font-mono text-[10px] text-ink-muted tabular-nums">
              {annualRate}% A.A.
            </span>
          </div>
          <div className="relative">
            <input
              type="number"
              step="0.1"
              min="0"
              max="100"
              value={annualRate}
              onChange={(e) => setAnnualRate(parseFloat(e.target.value) || 0)}
              className="ledger-input w-full pr-12 font-mono font-semibold tabular-nums"
            />
            <span className="absolute right-3 top-1/2 -translate-y-1/2 font-mono text-[11px] text-ink-muted">
              % a.a.
            </span>
          </div>
        </div>

        {/* Custom liquid assets simulator */}
        <div className="p-4 sm:p-5">
          <div className="flex items-center justify-between mb-2 gap-2">
            <span className="ledger-label">PATRIMÔNIO LÍQUIDO</span>
            <button
              type="button"
              onClick={() => setUseCustomAssets(!useCustomAssets)}
              className="font-mono text-[10px] uppercase tracking-wider text-ink-secondary hover:text-ink underline"
            >
              {useCustomAssets ? 'Usar saldo do app' : 'Simular valor'}
            </button>
          </div>
          <form onSubmit={handleApplyCustomAssets} className="flex gap-2">
            <div className="relative flex-1">
              <span className="absolute left-3 top-1/2 -translate-y-1/2 font-mono text-[11px] text-ink-muted">
                R$
              </span>
              <input
                type="number"
                step="0.01"
                disabled={!useCustomAssets}
                value={customAssets}
                onChange={(e) => setCustomAssets(e.target.value)}
                placeholder="0.00"
                className={`ledger-input w-full pl-9 font-mono font-semibold tabular-nums ${
                  !useCustomAssets ? 'bg-subtle text-ink-muted cursor-not-allowed' : ''
                }`}
              />
            </div>
            {useCustomAssets && (
              <button type="submit" className="btn-ink h-9">
                Aplicar
              </button>
            )}
          </form>
        </div>
      </div>

      {loading ? (
        <div className="ledger-panel p-12 text-center space-y-2">
          <div className="w-5 h-5 border-2 border-line border-t-ink rounded-full animate-spin mx-auto" />
          <p className="font-mono text-[11px] uppercase tracking-wider text-ink-muted">
            Calculando autonomia patrimonial...
          </p>
        </div>
      ) : data ? (
        <>
          {/* Editorial Diagnostic Masthead */}
          <div className="ledger-panel p-6">
            <div className="flex flex-col lg:flex-row items-start lg:items-center justify-between gap-6">
              <div className="space-y-3 max-w-xl">
                <span className={`stamp ${status.stamp}`}>
                  <StatusIcon className="w-3.5 h-3.5" />
                  <span>{status.label}</span>
                </span>

                <div className="space-y-1.5">
                  <h2 className="font-serif text-2xl sm:text-3xl font-normal text-ink leading-snug tracking-tight">
                    Seu patrimônio líquido cobre{' '}
                    <span className="font-mono font-semibold underline decoration-ledger decoration-2 underline-offset-4 tabular-nums">
                      {data.months_covered_essential} meses
                    </span>{' '}
                    de custos essenciais.
                  </h2>
                  <p className="text-xs text-ink-secondary leading-relaxed">
                    {status.desc} Considerando também gastos discricionários, a autonomia atual é de{' '}
                    <span className="font-mono font-semibold text-ink tabular-nums">
                      {data.months_covered_total} meses
                    </span>
                    .
                  </p>
                </div>

                <div className="pt-2 flex flex-wrap gap-6 font-mono text-xs tabular-nums">
                  <div>
                    <span className="ledger-label block">PATRIMÔNIO LÍQUIDO</span>
                    <strong className="text-ink text-sm font-semibold">
                      {formatCurrency(data.current_liquid_assets)}
                    </strong>
                  </div>
                  <div>
                    <span className="ledger-label block">CUSTO ESSENCIAL MENSAL</span>
                    <strong className="text-ledger text-sm font-semibold">
                      {formatCurrency(data.monthly_essential_avg)}/mês
                    </strong>
                  </div>
                </div>
              </div>

              {/* Precision Runway Ruler */}
              <div className="w-full lg:w-80 p-4 rounded-md bg-subtle/60 border border-line flex flex-col justify-center">
                <div className="flex items-center justify-between font-mono text-[11px] mb-2">
                  <span className="text-ink-muted uppercase tracking-wider">COBERTURA</span>
                  <span className="font-semibold text-ink tabular-nums">
                    {data.months_covered_essential} / 6.0 MESES
                  </span>
                </div>

                <div className="w-full h-2.5 rounded-[2px] bg-surface border border-line overflow-hidden">
                  <div
                    className={`h-full transition-all duration-500 ${
                      data.months_covered_essential >= 6
                        ? 'bg-ledger'
                        : data.months_covered_essential >= 3
                        ? 'bg-warn'
                        : 'bg-danger'
                    }`}
                    style={{
                      width: `${Math.min((data.months_covered_essential / 6) * 100, 100)}%`,
                    }}
                  />
                </div>

                <div className="flex justify-between font-mono text-[10px] text-ink-muted mt-2 tabular-nums">
                  <span>0M</span>
                  <span className="text-warn font-medium">3M (MÍN)</span>
                  <span className="text-ledger font-medium">6M (META)</span>
                </div>
              </div>
            </div>
          </div>

          {/* 3 Target Profile Cards */}
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            {data.targets.map((target) => {
              const hasTargetBase = target.target_amount > 0;
              const isReached = hasTargetBase && target.is_reached;
              return (
                <div
                  key={target.months}
                  className={`ledger-panel p-5 flex flex-col justify-between ${
                    isReached ? 'border-ledger/50' : ''
                  }`}
                >
                  <div className="space-y-3">
                    <div className="flex items-center justify-between gap-2">
                      <span className="ledger-label">{target.months} MESES DE AUTONOMIA</span>
                      {!hasTargetBase ? (
                        <span className="stamp border-line bg-subtle text-ink-muted">
                          SEM BASE
                        </span>
                      ) : isReached ? (
                        <span className="stamp border-ledger/40 bg-ledger-soft text-ledger">
                          <CheckCircle2 className="w-3 h-3" /> ATINGIDO
                        </span>
                      ) : (
                        <span className="stamp border-line bg-subtle text-ink-muted">
                          EM CONSTRUÇÃO
                        </span>
                      )}
                    </div>

                    <div>
                      <div className="font-mono text-2xl font-semibold text-ink tabular-nums">
                        {formatCurrency(target.target_amount)}
                      </div>
                      <p className="text-xs text-ink-secondary mt-1 leading-relaxed">
                        {target.profile_label}
                      </p>
                    </div>

                    <div className="pt-2.5 border-t border-line font-mono text-[11px] tabular-nums">
                      {!hasTargetBase ? (
                        <span className="text-ink-muted">
                          Registre despesas essenciais para dimensionar este alvo
                        </span>
                      ) : isReached ? (
                        <span className="text-ledger font-medium inline-flex items-center gap-1.5">
                          <CheckCircle2 className="w-3.5 h-3.5" />
                          Liquidez suficiente para este alvo
                        </span>
                      ) : (
                        <div className="flex items-center justify-between">
                          <span className="text-ink-muted">FALTAM PARA A META</span>
                          <strong className="text-danger font-semibold">
                            {formatCurrency(target.coverage_gap)}
                          </strong>
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Future inflation impact sub-ledger */}
                  <div className="mt-4 p-2.5 rounded-[4px] bg-subtle/60 border border-line space-y-1 font-mono text-[11px] tabular-nums">
                    <span className="text-[10px] uppercase tracking-wider text-ink-muted block">
                      Correção Inflação (+{annualRate}% a.a.)
                    </span>
                    <div className="flex justify-between text-ink-secondary">
                      <span>
                        12M: <strong className="text-ink">{formatCurrency(target.projected_12m)}</strong>
                      </span>
                      <span>
                        24M: <strong className="text-ink">{formatCurrency(target.projected_24m)}</strong>
                      </span>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>

          {/* Methodology Note */}
          <div className="border-l-2 border-ink bg-subtle/50 px-4 py-3 text-xs text-ink-secondary rounded-r-[4px] leading-relaxed">
            <strong className="text-ink font-semibold block mb-0.5">
              Metodologia da Reserva Dinâmica
            </strong>
            A reserva é dimensionada estritamente sobre categorias marcadas como{' '}
            <strong className="text-ink">Essenciais</strong> (moradia, alimentação básica, contas fixas e saúde). Em períodos de transição de renda, despesas discricionárias são suspensas, ampliando a autonomia real do capital líquido.
          </div>
        </>
      ) : null}
    </div>
  );
}
