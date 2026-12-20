import unittest
from sqlalchemy import create_engine, text
from sqlalchemy.orm import sessionmaker

from backend.app.database import Base, ensure_schema_migrations, engine as prod_engine
from backend.app import models, schemas, crud
from backend.app.seed import DEFAULT_CATEGORIES
from backend.app.services.categorizer import (
    clean_bank_description,
    compute_similarity,
    CategorizationEngine,
    assign_similarity_clusters,
    learn_or_update_rule,
)
from backend.app.services.statement_parser import process_statement_file
from backend.app.services.recurrences import (
    compute_equivalent_amounts,
    get_month_occurrences,
    get_recurrences_month_summary,
    detect_recurring_candidates,
)
from backend.app.routers.recurrences import (
    create_recurrence,
    confirm_recurrence_occurrence,
    skip_recurrence_occurrence,
)


class TestFinFlowV2Backend(unittest.TestCase):
    def setUp(self):
        self.engine = create_engine("sqlite:///:memory:", connect_args={"check_same_thread": False})
        Base.metadata.create_all(bind=self.engine)
        ensure_schema_migrations(self.engine)
        self.SessionLocal = sessionmaker(autocommit=False, autoflush=False, bind=self.engine)
        self.db = self.SessionLocal()

        # Seed default categories
        self.cat_map = {}
        for cdata in DEFAULT_CATEGORIES:
            cat = models.Category(**cdata)
            self.db.add(cat)
            self.db.flush()
            self.cat_map[cat.name] = cat.id
        self.db.commit()

    def tearDown(self):
        self.db.close()
        self.engine.dispose()

    def test_01_production_db_migration_and_category_delete_preserves_transactions(self):
        # Verify prod_engine migration runs cleanly
        ensure_schema_migrations(prod_engine)

        # Create a category and a transaction, then delete category
        cat = crud.create_category(
            self.db,
            schemas.CategoryCreate(name="Temp Categoria", type="EXPENSE", color="#123456", icon="Tag", is_essential=False)
        )
        tx = crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Compra Teste",
                amount=50.0,
                date="2026-11-10",
                type="EXPENSE",
                category_id=cat.id
            )
        )
        self.assertEqual(tx.category_id, cat.id)
        self.assertEqual(tx.normalized_description, "compra teste")

        # Delete category -> transaction must survive with category_id=None
        deleted = crud.delete_category(self.db, cat.id)
        self.assertTrue(deleted)

        surviving_tx = crud.get_transaction(self.db, tx.id)
        self.assertIsNotNone(surviving_tx)
        self.assertIsNone(surviving_tx.category_id)

    def test_02_bank_description_cleaning_and_similarity_engine(self):
        cleaned = clean_bank_description("PIX ENVIADO - Maria Clara Maquiagem 15/10 *4829")
        self.assertIn("maria clara maquiagem", cleaned)

        cleaned_drogasil = clean_bank_description("COMPRA CARTAO *1234 DROGASIL 05/10")
        self.assertEqual(cleaned_drogasil, "drogasil")

        # Seed a historical categorized transaction
        saude_id = self.cat_map["Saúde & Farmácia"]
        crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Drogasil Filial 42",
                amount=89.90,
                date="2026-10-05",
                type="EXPENSE",
                category_id=saude_id,
            )
        )

        # Engine should match a noisy statement line by historical similarity
        engine = CategorizationEngine(self.db)
        pred = engine.predict("COMPRA NO DEBITO *9912 DROGASIL 12/11", "EXPENSE", 92.00)
        self.assertEqual(pred["category_id"], saude_id)
        self.assertEqual(pred["source"], "SIMILARITY")
        self.assertGreaterEqual(pred["confidence"], 0.85)

        # Learn a user rule and verify it takes Tier-1 priority (confidence=1.0, source=RULE)
        compras_id = self.cat_map["Compras Pessoais"]
        learn_or_update_rule(
            self.db,
            description="PIX ENVIADO ANA BEATRIZ",
            tx_type="EXPENSE",
            category_id=compras_id,
        )
        engine_with_rule = CategorizationEngine(self.db)
        pred_rule = engine_with_rule.predict("PIX ENVIADO - ANA BEATRIZ 15/11", "EXPENSE", 100.0)
        self.assertEqual(pred_rule["category_id"], compras_id)
        self.assertEqual(pred_rule["source"], "RULE")
        self.assertEqual(pred_rule["confidence"], 1.0)

    def test_03_duplicate_detection_avoids_pix_prefix_false_positives(self):
        # Insert an existing PIX transaction on 2026-11-10 for R$ 100.00 to JOAO SILVA
        crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="PIX ENVIADO - JOAO SILVA",
                amount=100.0,
                date="2026-11-10",
                type="EXPENSE",
                category_id=self.cat_map["Outros Gastos"],
            )
        )

        # Parse a CSV statement with TWO transactions on 2026-11-10 for R$ 100.00:
        # 1) PIX ENVIADO - JOAO SILVA (true duplicate)
        # 2) PIX ENVIADO - MARIA CLARA (different recipient, NOT a duplicate!)
        csv_content = (
            "Data;Descricao;Valor\n"
            "10/11/2026;PIX ENVIADO - JOAO SILVA;-100,00\n"
            "10/11/2026;PIX ENVIADO - MARIA CLARA;-100,00\n"
        )
        parsed = process_statement_file(csv_content.encode("utf-8"), "extrato.csv", self.db)
        self.assertEqual(len(parsed), 2)
        self.assertTrue(parsed[0]["is_duplicate"])
        self.assertFalse(parsed[1]["is_duplicate"])

    def test_04_recurring_cost_day_15_lifecycle_and_statement_reconciliation(self):
        compras_id = self.cat_map["Compras Pessoais"]

        # Create the recurring item: R$ 100 every 15th for girlfriend's makeup
        rec_out = create_recurrence(
            schemas.RecurringItemCreate(
                title="Maquiagem da Namorada",
                description="PIX Namorada Maquiagem",
                match_keywords="maria clara, maquiagem, namorada",
                amount=100.0,
                is_variable_amount=False,
                type="EXPENSE",
                sub_type="REGULAR",
                category_id=compras_id,
                payment_method="PIX",
                kind="FIXED_PERSONAL",
                frequency="MONTHLY",
                day_of_month=15,
                start_date="2026-01-01",
            ),
            db=self.db,
        )
        self.assertEqual(rec_out.monthly_equivalent, 100.0)
        self.assertEqual(rec_out.annualized_amount, 1200.0)

        # Verify occurrence in 2026-11
        summary_nov = get_recurrences_month_summary(self.db, "2026-11")
        self.assertEqual(summary_nov["total_fixed_expenses"], 100.0)
        self.assertEqual(summary_nov["pending_expenses"], 100.0)
        self.assertEqual(len(summary_nov["occurrences"]), 1)
        self.assertEqual(summary_nov["occurrences"][0]["due_date"], "2026-11-15")

        # Confirm occurrence for 2026-11 -> should create Transaction and mark PAID
        tx_confirmed = confirm_recurrence_occurrence(
            rec_id=rec_out.id,
            payload=schemas.RecurrenceConfirmRequest(period="2026-11", date="2026-11-15", actual_amount=100.0),
            db=self.db,
        )
        self.assertEqual(tx_confirmed.recurring_id, rec_out.id)
        self.assertEqual(tx_confirmed.amount, 100.0)

        summary_nov_after = get_recurrences_month_summary(self.db, "2026-11")
        self.assertEqual(summary_nov_after["paid_expenses"], 100.0)
        self.assertEqual(summary_nov_after["pending_expenses"], 0.0)
        self.assertEqual(summary_nov_after["occurrences"][0]["status"], "PAID")

        # Test skipping 2026-12
        skip_recurrence_occurrence(
            rec_id=rec_out.id,
            payload=schemas.RecurrenceSkipRequest(period="2026-12", reason="Presente de Natal antecipado"),
            db=self.db,
        )
        summary_dec = get_recurrences_month_summary(self.db, "2026-12")
        self.assertEqual(summary_dec["occurrences"][0]["status"], "SKIPPED")
        self.assertEqual(summary_dec["pending_expenses"], 0.0)

        # Test statement reconciliation for 2026-10 (unpaid month)
        csv_oct = (
            "Data;Descricao;Valor\n"
            "15/10/2026;PIX ENVIADO - MARIA CLARA MAQUIAGEM;-100,00\n"
        )
        parsed_oct = process_statement_file(csv_oct.encode("utf-8"), "outubro.csv", self.db)
        self.assertEqual(len(parsed_oct), 1)
        self.assertEqual(parsed_oct[0]["recurring_id"], rec_out.id)
        self.assertEqual(parsed_oct[0]["recurring_period"], "2026-10")
        self.assertEqual(parsed_oct[0]["category_id"], compras_id)
        self.assertEqual(parsed_oct[0]["categorization_source"], "RECURRING")

    def test_05_dashboard_overview_safe_to_spend_and_50_30_20(self):
        # Add income R$ 5000 in 2026-11
        crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Salário Mensal",
                amount=5000.0,
                date="2026-11-05",
                type="INCOME",
                sub_type="SALARY",
                category_id=self.cat_map["Salário Mensal"],
            )
        )
        # Add essential expense R$ 2000
        crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Aluguel",
                amount=2000.0,
                date="2026-11-06",
                type="EXPENSE",
                category_id=self.cat_map["Moradia & Contas"],
            )
        )
        # Add pending recurring expense R$ 100 on 2026-11-15
        create_recurrence(
            schemas.RecurringItemCreate(
                title="Maquiagem Namorada",
                amount=100.0,
                type="EXPENSE",
                category_id=self.cat_map["Compras Pessoais"],
                kind="FIXED_PERSONAL",
                frequency="MONTHLY",
                day_of_month=15,
                start_date="2026-01-01",
            ),
            db=self.db,
        )

        overview = crud.get_dashboard_overview(self.db, target_month="2026-11")
        self.assertEqual(overview.month_income, 5000.0)
        self.assertEqual(overview.month_expense, 2000.0)
        self.assertEqual(overview.month_net, 3000.0)
        self.assertEqual(overview.pending_recurring_expenses, 100.0)
        # Safe-to-spend = 5000 - 2000 (realized) - 100 (pending recurring) = 2900
        self.assertEqual(overview.safe_to_spend, 2900.0)
        self.assertEqual(overview.projected_month_net, 2900.0)
        self.assertEqual(overview.rule_50_30_20.essential_pct, 40.0)
        self.assertEqual(len(overview.upcoming_recurrences), 1)

    def test_06_invoice_category_and_deduct_from_invoice(self):
        # Create an invoice category and a R$ 500.00 fatura transaction in 2026-12
        invoice_cat = crud.create_category(
            self.db,
            schemas.CategoryCreate(
                name="Fatura Nubank",
                type="EXPENSE",
                color="#4F46E5",
                icon="CreditCard",
                is_essential=False,
                is_invoice=True,
            ),
        )
        self.assertTrue(invoice_cat.is_invoice)

        invoice_tx = crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Pagamento Fatura Nubank",
                amount=500.0,
                date="2026-12-05",
                type="EXPENSE",
                category_id=invoice_cat.id,
            ),
        )

        candidates = crud.get_invoice_candidates(self.db, month="2026-12")
        self.assertEqual(len(candidates), 1)
        self.assertEqual(candidates[0].id, invoice_tx.id)

        # Deduct R$ 150.00 for Pharmacy -> invoice drops to R$ 350.00
        crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Drogasil",
                amount=150.0,
                date="2026-12-06",
                type="EXPENSE",
                category_id=self.cat_map["Saúde & Farmácia"],
                deduct_from_invoice_id=invoice_tx.id,
            ),
        )
        refreshed_invoice = crud.get_transaction(self.db, invoice_tx.id)
        self.assertIsNotNone(refreshed_invoice)
        self.assertEqual(refreshed_invoice.amount, 350.0)

        # Deduct remaining R$ 350.00 -> invoice is fully deducted and deleted
        crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Supermercado",
                amount=350.0,
                date="2026-12-07",
                type="EXPENSE",
                category_id=self.cat_map["Alimentação & Mercado"],
                deduct_from_invoice_id=invoice_tx.id,
            ),
        )
        self.assertIsNone(crud.get_transaction(self.db, invoice_tx.id))
        self.assertEqual(len(crud.get_invoice_candidates(self.db, month="2026-12")), 0)

    def test_07_itau_xlsx_invoice_parse(self):
        import io
        import zipfile
        from app.services.statement_parser import process_statement_file

        sheet_xml = """<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="10"><c r="B10" t="inlineStr"><is><t>Demonstrativo de Lançamentos</t></is></c></row>
    <row r="11"><c r="B11" t="inlineStr"><is><t>Fatura fechada - Dezembro/2026</t></is></c></row>
    <row r="12">
      <c r="F12" t="inlineStr"><is><t>Valor total</t></is></c>
      <c r="I12" t="inlineStr"><is><t>Vencimento</t></is></c>
    </row>
    <row r="13">
      <c r="F13" t="inlineStr"><is><t>R$ 1,558.00</t></is></c>
      <c r="I13" t="inlineStr"><is><t>16/12/2026</t></is></c>
    </row>
    <row r="17">
      <c r="B17" t="inlineStr"><is><t>Data</t></is></c>
      <c r="C17" t="inlineStr"><is><t>Lançamento</t></is></c>
      <c r="D17" t="inlineStr"><is><t>Parcelamento</t></is></c>
      <c r="E17" t="inlineStr"><is><t>Valor</t></is></c>
      <c r="F17" t="inlineStr"><is><t>Titularidade</t></is></c>
      <c r="H17" t="inlineStr"><is><t>Tipo do cartão</t></is></c>
      <c r="I17" t="inlineStr"><is><t>Número final</t></is></c>
    </row>
    <row r="18">
      <c r="C18" t="inlineStr"><is><t>Valor da fatura anterior</t></is></c>
      <c r="E18" t="inlineStr"><is><t>R$ 1,621.64</t></is></c>
    </row>
    <row r="19">
      <c r="B19" t="inlineStr"><is><t>07/12/2026</t></is></c>
      <c r="C19" t="inlineStr"><is><t>LOJAS AMERICANAS 157RIO DE JANEIRBRA</t></is></c>
      <c r="E19" t="inlineStr"><is><t>R$ 32.99</t></is></c>
      <c r="F19" t="inlineStr"><is><t>Titular</t></is></c>
      <c r="H19" t="inlineStr"><is><t>Cartão físico</t></is></c>
      <c r="I19" t="inlineStr"><is><t>****1234</t></is></c>
    </row>
    <row r="20">
      <c r="B20" t="inlineStr"><is><t>08/12/2026</t></is></c>
      <c r="C20" t="inlineStr"><is><t>DROGASIL</t></is></c>
      <c r="D20" t="inlineStr"><is><t>02/03</t></is></c>
      <c r="E20"><v>125.01</v></c>
    </row>
  </sheetData>
</worksheet>"""

        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as zf:
            zf.writestr("xl/worksheets/sheet1.xml", sheet_xml)

        parsed = process_statement_file(
            buf.getvalue(), "fatura_itau.xlsx", self.db, return_metadata=True
        )
        self.assertTrue(parsed["is_credit_card_invoice"])
        self.assertEqual(parsed["invoice_metadata"]["period_label"], "Fatura fechada - Dezembro/2026")
        self.assertEqual(parsed["invoice_metadata"]["total_amount"], 1558.0)
        self.assertEqual(parsed["invoice_metadata"]["due_date"], "2026-12-16")
        self.assertEqual(parsed["invoice_metadata"]["due_month"], "2026-12")

        txs = parsed["transactions"]
        self.assertEqual(len(txs), 2)
        self.assertEqual(txs[0]["date"], "2026-12-07")
        self.assertEqual(txs[0]["amount"], 32.99)
        self.assertEqual(txs[0]["type"], "EXPENSE")
        self.assertEqual(txs[0]["payment_method"], "Cartão de Crédito")
        self.assertEqual(txs[1]["description"], "DROGASIL (02/03)")
        self.assertEqual(txs[1]["amount"], 125.01)

    def test_08_convert_income_transaction_to_recurring_does_not_double_count(self):
        sal_id = self.cat_map["Salário Mensal"]

        # 1. User creates an income transaction in 2026-12
        tx = crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Salário Empresa X",
                amount=5000.0,
                date="2026-12-05",
                type="INCOME",
                sub_type="SALARY",
                category_id=sal_id,
            ),
        )

        # 2. User converts that transaction to a recurring income (passing source_transaction_id, even with a renamed title)
        rec = create_recurrence(
            schemas.RecurringItemCreate(
                title="Renda Principal",
                description="Salário Empresa X",
                amount=5000.0,
                type="INCOME",
                sub_type="SALARY",
                category_id=sal_id,
                kind="RECURRING_INCOME",
                frequency="MONTHLY",
                day_of_month=5,
                start_date="2026-12-05",
                source_transaction_id=tx.id,
            ),
            db=self.db,
        )

        refreshed_tx = crud.get_transaction(self.db, tx.id)
        self.assertEqual(refreshed_tx.recurring_id, rec.id)
        self.assertEqual(refreshed_tx.recurring_period, "2026-12")

        overview = crud.get_dashboard_overview(self.db, target_month="2026-12")
        self.assertEqual(overview.month_income, 5000.0)
        self.assertEqual(overview.pending_recurring_income, 0.0)
        self.assertEqual(overview.safe_to_spend, 5000.0)
        self.assertEqual(overview.projected_month_net, 5000.0)

        # 3. In the next month (2027-01), no transaction yet -> pending_recurring_income = 5000
        overview_next = crud.get_dashboard_overview(self.db, target_month="2027-01")
        self.assertEqual(overview_next.month_income, 0.0)
        self.assertEqual(overview_next.pending_recurring_income, 5000.0)
        self.assertEqual(overview_next.safe_to_spend, 5000.0)

        # 4. If user manually adds a matching transaction in 2027-01, it auto-reconciles and doesn't double-count
        tx_jan = crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Salário Empresa X",
                amount=5000.0,
                date="2027-01-05",
                type="INCOME",
                sub_type="SALARY",
                category_id=sal_id,
            ),
        )
        self.assertEqual(tx_jan.recurring_id, rec.id)
        self.assertEqual(tx_jan.recurring_period, "2027-01")
        overview_next_after = crud.get_dashboard_overview(self.db, target_month="2027-01")
        self.assertEqual(overview_next_after.month_income, 5000.0)
        self.assertEqual(overview_next_after.pending_recurring_income, 0.0)
        self.assertEqual(overview_next_after.safe_to_spend, 5000.0)

        # 5. Legacy/unlinked transaction already in DB (recurring_id=None) also does not double-count
        tx_feb = models.Transaction(
            description="Salário Empresa X",
            normalized_description="salario empresa x",
            amount=5000.0,
            date="2027-02-05",
            type="INCOME",
            sub_type="SALARY",
            category_id=sal_id,
            payment_method="PIX",
            recurring_id=None,
            recurring_period=None,
        )
        self.db.add(tx_feb)
        self.db.commit()
        overview_feb = crud.get_dashboard_overview(self.db, target_month="2027-02")
        self.assertEqual(overview_feb.month_income, 5000.0)
        self.assertEqual(overview_feb.pending_recurring_income, 0.0)
        self.assertEqual(overview_feb.safe_to_spend, 5000.0)

    def test_09_auto_generated_recurring_tx_replaced_by_real_ofx_without_double_counting(self):
        sal_id = self.cat_map["Salário Mensal"]

        # Create recurring salary on day 15 with auto_create_transaction=True
        rec = create_recurrence(
            schemas.RecurringItemCreate(
                title="REMUNERACAO SALARIO",
                description="REMUNERACAO SALARIO",
                amount=1865.76,
                type="INCOME",
                sub_type="SALARY",
                category_id=sal_id,
                kind="RECURRING_INCOME",
                frequency="MONTHLY",
                day_of_month=15,
                start_date="2026-11-01",
                auto_create_transaction=True,
            ),
            db=self.db,
        )

        # Trigger auto-generation for 2026-11 (creates 2026-11-15 placeholder)
        ov1 = crud.get_dashboard_overview(self.db, target_month="2026-11")
        self.assertEqual(ov1.month_income, 1865.76)
        self.assertEqual(ov1.pending_recurring_income, 0.0)

        # Now parse an OFX/CSV statement with the real bank credit on Friday 13/11/2026
        csv_nov = "Data;Descricao;Valor\n13/11/2026;REMUNERACAO SALARIO;1865,76\n"
        parsed = process_statement_file(csv_nov.encode("utf-8"), "extrato.csv", self.db)
        self.assertEqual(len(parsed), 1)
        self.assertFalse(parsed[0]["is_duplicate"])
        self.assertEqual(parsed[0]["recurring_id"], rec.id)
        self.assertEqual(parsed[0]["recurring_period"], "2026-11")

        # Also simulate an already-existing stale duplicate pair in DB (auto-created 15/11 + unlinked OFX 13/11)
        ofx_tx = models.Transaction(
            description="REMUNERACAO SALARIO",
            normalized_description="remuneracao salario",
            external_id="OFX-20261113-1",
            amount=1865.76,
            date="2026-11-13",
            type="INCOME",
            sub_type="SALARY",
            category_id=sal_id,
            payment_method="Outros",
            notes="Importado de Extrato Conta Corrente.ofx",
            categorization_source="SIMILARITY",
            recurring_id=None,
            recurring_period=None,
        )
        self.db.add(ofx_tx)
        self.db.commit()

        # Loading dashboard overview for 2026-11 must automatically replace the 15/11 placeholder with 13/11
        ov2 = crud.get_dashboard_overview(self.db, target_month="2026-11")
        self.assertEqual(ov2.month_income, 1865.76)
        self.assertEqual(ov2.pending_recurring_income, 0.0)
        self.assertEqual(ov2.safe_to_spend, 1865.76)

        nov_txs = crud.get_transactions(self.db, month="2026-11")
        self.assertEqual(len(nov_txs), 1)
        self.assertEqual(nov_txs[0].date, "2026-11-13")
        self.assertEqual(nov_txs[0].recurring_id, rec.id)
        self.assertEqual(nov_txs[0].recurring_period, "2026-11")

    def test_10_monthly_salary_due_day_30_matches_earlier_same_month_without_source_id(self):
        sal_id = self.cat_map["Salário Mensal"]

        # Existing November salary paid on 13/11/2026 (17 days before day 30)
        tx_nov = crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="REMUNERACAO SALARIO",
                amount=1865.76,
                date="2026-11-13",
                type="INCOME",
                sub_type="SALARY",
                category_id=sal_id,
            ),
        )

        # User adds recurring income for day 30 starting in Nov WITHOUT source_transaction_id
        rec = create_recurrence(
            schemas.RecurringItemCreate(
                title="REMUNERACAO SALARIO",
                description="REMUNERACAO SALARIO",
                amount=1865.76,
                type="INCOME",
                sub_type="SALARY",
                category_id=sal_id,
                kind="RECURRING_INCOME",
                frequency="MONTHLY",
                day_of_month=30,
                start_date="2026-11-01",
                auto_create_transaction=True,
                source_transaction_id=None,
            ),
            db=self.db,
        )

        ov = crud.get_dashboard_overview(self.db, target_month="2026-11")
        self.assertEqual(ov.month_income, 1865.76)
        self.assertEqual(ov.pending_recurring_income, 0.0)
        self.assertEqual(ov.safe_to_spend, 1865.76)

        nov_txs = crud.get_transactions(self.db, month="2026-11")
        self.assertEqual(len(nov_txs), 1)
        self.assertEqual(nov_txs[0].id, tx_nov.id)
        self.assertEqual(nov_txs[0].recurring_id, rec.id)
        self.assertEqual(nov_txs[0].recurring_period, "2026-11")

    def test_11_dual_advance_day_15_and_salary_day_30_match_closest_tx_without_duplicating(self):
        sal_id = self.cat_map["Salário Mensal"]

        # November has both advance (13/11) and salary (28/11) with identical description & amount
        tx_adv_nov = crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="REMUNERACAO SALARIO",
                amount=1865.76,
                date="2026-11-13",
                type="INCOME",
                sub_type="ADVANCE",
                category_id=sal_id,
            ),
        )
        tx_sal_nov = crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="REMUNERACAO SALARIO",
                amount=1865.76,
                date="2026-11-28",
                type="INCOME",
                sub_type="SALARY",
                category_id=sal_id,
            ),
        )

        # User already added December's advance (day 15, starting in Dec)
        create_recurrence(
            schemas.RecurringItemCreate(
                title="REMUNERACAO SALARIO",
                description="REMUNERACAO SALARIO",
                amount=1865.76,
                type="INCOME",
                sub_type="ADVANCE",
                category_id=sal_id,
                kind="RECURRING_INCOME",
                frequency="MONTHLY",
                day_of_month=15,
                start_date="2026-12-15",
                auto_create_transaction=True,
            ),
            db=self.db,
        )

        # User adds salary (day 30) starting from November without source_transaction_id
        rec_sal = create_recurrence(
            schemas.RecurringItemCreate(
                title="REMUNERACAO SALARIO",
                description="REMUNERACAO SALARIO",
                amount=1865.76,
                type="INCOME",
                sub_type="SALARY",
                category_id=sal_id,
                kind="RECURRING_INCOME",
                frequency="MONTHLY",
                day_of_month=30,
                start_date="2026-11-01",
                auto_create_transaction=True,
            ),
            db=self.db,
        )

        ov_nov = crud.get_dashboard_overview(self.db, target_month="2026-11")
        self.assertEqual(round(ov_nov.month_income, 2), 3731.52)
        self.assertEqual(ov_nov.pending_recurring_income, 0.0)
        self.assertEqual(round(ov_nov.safe_to_spend, 2), 3731.52)

        nov_txs = crud.get_transactions(self.db, month="2026-11")
        self.assertEqual(len(nov_txs), 2)
        refreshed_adv = crud.get_transaction(self.db, tx_adv_nov.id)
        refreshed_sal = crud.get_transaction(self.db, tx_sal_nov.id)
        self.assertIsNone(refreshed_adv.recurring_id)
        self.assertEqual(refreshed_sal.recurring_id, rec_sal.id)
        self.assertEqual(refreshed_sal.recurring_period, "2026-11")

    def test_12_recurring_amount_adapts_to_latest_real_transaction(self):
        moradia_id = self.cat_map["Moradia & Contas"]

        # Create fixed electricity bill at R$ 150 (even with is_variable_amount=False)
        rec = create_recurrence(
            schemas.RecurringItemCreate(
                title="Conta de Luz",
                description="CONTA DE LUZ ENEL",
                amount=150.0,
                is_variable_amount=False,
                type="EXPENSE",
                category_id=moradia_id,
                kind="FIXED_BILL",
                frequency="MONTHLY",
                day_of_month=10,
                start_date="2026-10-01",
                auto_create_transaction=False,
            ),
            db=self.db,
        )

        # Month 2026-10: paid R$ 150
        crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="CONTA DE LUZ ENEL",
                amount=150.0,
                date="2026-10-10",
                type="EXPENSE",
                category_id=moradia_id,
            ),
        )
        # Month 2026-11: consumption rises to R$ 200 (+33.3% / amt_diff_ratio = 0.25)
        tx_nov = crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="CONTA DE LUZ ENEL",
                amount=200.0,
                date="2026-11-10",
                type="EXPENSE",
                category_id=moradia_id,
            ),
        )
        self.assertEqual(tx_nov.recurring_id, rec.id)
        self.assertEqual(tx_nov.recurring_period, "2026-11")

        # Recurring rule automatically adapts from 150 to 200
        refreshed_rec = self.db.query(models.RecurringItem).filter(models.RecurringItem.id == rec.id).first()
        self.assertEqual(refreshed_rec.amount, 200.0)

        # Next month (2026-12) forecast uses R$ 200, not R$ 150
        dec_summary = get_recurrences_month_summary(self.db, "2026-12")
        self.assertEqual(dec_summary["pending_expenses"], 200.0)

        # Backfilling an OLDER transaction (2026-09 at R$ 140) must NOT downgrade from 200 to 140
        rec_item = self.db.query(models.RecurringItem).filter(models.RecurringItem.id == rec.id).first()
        rec_item.start_date = "2026-09-01"
        self.db.commit()
        crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="CONTA DE LUZ ENEL",
                amount=140.0,
                date="2026-09-10",
                type="EXPENSE",
                category_id=moradia_id,
            ),
        )
        refreshed_rec2 = self.db.query(models.RecurringItem).filter(models.RecurringItem.id == rec.id).first()
        self.assertEqual(refreshed_rec2.amount, 200.0)

        # Confirming 2026-12 with actual_amount=220 updates the rule to 220
        confirm_recurrence_occurrence(
            rec_id=rec.id,
            payload=schemas.RecurrenceConfirmRequest(period="2026-12", date="2026-12-10", actual_amount=220.0),
            db=self.db,
        )
        refreshed_rec3 = self.db.query(models.RecurringItem).filter(models.RecurringItem.id == rec.id).first()
        self.assertEqual(refreshed_rec3.amount, 220.0)

    def test_13_investments_crud_and_summary(self):
        from backend.app.routers.investments import get_investments_summary

        inv_rf = models.Investment(
            name="Tesouro Selic 2029",
            ticker="SELIC29",
            asset_class="FIXED_INCOME",
            institution="Nubank",
            operation_type="BUY",
            date="2026-11-10",
            amount=1000.0,
            current_value=1080.0,
            indexer="100% SELIC",
        )
        inv_fii = models.Investment(
            name="CSHG Logística",
            ticker="HGLG11",
            asset_class="FIIS",
            institution="XP",
            operation_type="BUY",
            date="2026-11-15",
            quantity=10.0,
            unit_price=160.0,
            amount=1600.0,
        )
        inv_sell = models.Investment(
            name="Tesouro Selic 2029",
            ticker="SELIC29",
            asset_class="FIXED_INCOME",
            institution="Nubank",
            operation_type="SELL",
            date="2026-12-01",
            amount=200.0,
        )
        inv_div = models.Investment(
            name="CSHG Logística",
            ticker="HGLG11",
            asset_class="FIIS",
            institution="XP",
            operation_type="DIVIDEND",
            date="2026-12-15",
            amount=11.0,
        )
        self.db.add_all([inv_rf, inv_fii, inv_sell, inv_div])
        self.db.commit()

        summary = get_investments_summary(self.db)
        self.assertEqual(summary["total_invested"], 2600.0)
        self.assertEqual(summary["total_redeemed"], 200.0)
        self.assertEqual(summary["total_dividends"], 11.0)
        self.assertEqual(summary["net_invested"], 2400.0)
        # current = (1080 + 1600) - 200 = 2480
        self.assertEqual(summary["current_portfolio_value"], 2480.0)
        self.assertTrue(summary["has_current_values"])
        self.assertEqual(summary["total_return_amount"], 80.0)
        self.assertEqual(summary["classes_count"], 2)
        self.assertEqual(summary["entries_count"], 4)

    def test_14_emergency_fund_uses_selected_investments(self):
        # Add essential expense of R$ 1000/month
        crud.create_transaction(
            self.db,
            schemas.TransactionCreate(
                description="Aluguel",
                amount=1000.0,
                date="2026-12-05",
                type="EXPENSE",
                category_id=self.cat_map["Moradia & Contas"],
            ),
        )

        # Two investments: Tesouro Selic marked as emergency fund (current_value=6200), Ação NOT marked (5000)
        inv_reserve = models.Investment(
            name="Tesouro Selic 2029",
            asset_class="FIXED_INCOME",
            operation_type="BUY",
            date="2026-12-01",
            amount=6000.0,
            current_value=6200.0,
            is_emergency_fund=True,
        )
        inv_stock = models.Investment(
            name="Ação XPTO",
            asset_class="STOCKS",
            operation_type="BUY",
            date="2026-12-02",
            amount=5000.0,
            is_emergency_fund=False,
        )
        inv_redemption = models.Investment(
            name="Tesouro Selic 2029",
            asset_class="FIXED_INCOME",
            operation_type="SELL",
            date="2026-12-10",
            amount=200.0,
            is_emergency_fund=True,
        )
        self.db.add_all([inv_reserve, inv_stock, inv_redemption])
        self.db.commit()

        ef = crud.calculate_emergency_fund(self.db, lookback_months=3, annual_inflation_rate=4.5)
        self.assertEqual(ef.reserve_source, "investments")
        self.assertEqual(ef.emergency_investments_count, 1)
        # 6200 - 200 = 6000 -> covers 6.0 months of R$ 1000 essential cost
        self.assertEqual(ef.emergency_investments_total, 6000.0)
        self.assertEqual(ef.current_liquid_assets, 6000.0)
        self.assertEqual(ef.months_covered_essential, 6.0)
        self.assertTrue(ef.targets[1].is_reached)  # 6 months target


if __name__ == "__main__":
    unittest.main()
