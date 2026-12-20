from sqlalchemy import Column, Integer, String, Float, Boolean, DateTime, ForeignKey, Text
from sqlalchemy.orm import relationship
from datetime import datetime
from .database import Base


class Category(Base):
    __tablename__ = "categories"

    id = Column(Integer, primary_key=True, index=True)
    name = Column(String(100), unique=True, nullable=False, index=True)
    type = Column(String(20), nullable=False, default="EXPENSE")  # 'INCOME' or 'EXPENSE'
    color = Column(String(20), default="#6366F1")
    icon = Column(String(50), default="Tag")
    is_essential = Column(Boolean, default=False)  # For inflation projection (essential vs lifestyle)
    is_invoice = Column(Boolean, default=False)  # Marks credit card bill/invoice categories for deduction
    created_at = Column(DateTime, default=datetime.utcnow)

    transactions = relationship("Transaction", back_populates="category", passive_deletes=True)
    budget = relationship("CategoryBudget", back_populates="category", uselist=False, cascade="all, delete-orphan")


class CategoryBudget(Base):
    __tablename__ = "category_budgets"

    id = Column(Integer, primary_key=True, index=True)
    category_id = Column(Integer, ForeignKey("categories.id", ondelete="CASCADE"), nullable=False, unique=True, index=True)
    monthly_limit = Column(Float, nullable=False, default=0.0)
    created_at = Column(DateTime, default=datetime.utcnow)
    updated_at = Column(DateTime, default=datetime.utcnow, onupdate=datetime.utcnow)

    category = relationship("Category", back_populates="budget")


class CategorizationRule(Base):
    __tablename__ = "categorization_rules"

    id = Column(Integer, primary_key=True, index=True)
    pattern = Column(String(255), nullable=False, index=True)
    raw_example = Column(String(255), nullable=True)
    match_type = Column(String(20), nullable=False, default="CONTAINS")  # 'CONTAINS', 'EXACT', 'STARTS_WITH', 'REGEX'
    transaction_type = Column(String(20), nullable=False, default="EXPENSE")  # 'EXPENSE' or 'INCOME'
    category_id = Column(Integer, ForeignKey("categories.id", ondelete="CASCADE"), nullable=False, index=True)
    min_amount = Column(Float, nullable=True)
    max_amount = Column(Float, nullable=True)
    priority = Column(Integer, default=100)
    hits_count = Column(Integer, default=0)
    is_active = Column(Boolean, default=True)
    created_at = Column(DateTime, default=datetime.utcnow)

    category = relationship("Category")


class RecurringItem(Base):
    __tablename__ = "recurring_items"

    id = Column(Integer, primary_key=True, index=True)
    title = Column(String(255), nullable=False)
    description = Column(String(255), nullable=True)
    match_keywords = Column(String(255), nullable=True)
    amount = Column(Float, nullable=False)
    is_variable_amount = Column(Boolean, default=False)
    type = Column(String(20), nullable=False, default="EXPENSE")  # 'EXPENSE' or 'INCOME'
    sub_type = Column(String(30), nullable=False, default="REGULAR")
    category_id = Column(Integer, ForeignKey("categories.id", ondelete="SET NULL"), nullable=True)
    payment_method = Column(String(50), nullable=True, default="PIX")
    kind = Column(String(30), nullable=False, default="FIXED_PERSONAL")  # 'FIXED_BILL', 'SUBSCRIPTION', 'FIXED_PERSONAL', 'INSTALLMENT', 'RECURRING_INCOME'
    frequency = Column(String(20), nullable=False, default="MONTHLY")  # 'MONTHLY', 'BIWEEKLY', 'WEEKLY', 'YEARLY'
    day_of_month = Column(Integer, nullable=True)  # 1..31
    day_of_week = Column(Integer, nullable=True)  # 0..6 (0=Monday)
    month_of_year = Column(Integer, nullable=True)  # 1..12
    start_date = Column(String(10), nullable=False)  # YYYY-MM-DD
    end_date = Column(String(10), nullable=True)  # YYYY-MM-DD
    total_installments = Column(Integer, nullable=True)
    auto_create_transaction = Column(Boolean, default=False)
    is_active = Column(Boolean, default=True)
    notes = Column(Text, nullable=True)
    created_at = Column(DateTime, default=datetime.utcnow)
    updated_at = Column(DateTime, default=datetime.utcnow, onupdate=datetime.utcnow)

    category = relationship("Category")
    transactions = relationship("Transaction", back_populates="recurring_item", passive_deletes=True)
    skips = relationship("RecurringSkip", back_populates="recurring_item", cascade="all, delete-orphan")


class RecurringSkip(Base):
    __tablename__ = "recurring_skips"

    id = Column(Integer, primary_key=True, index=True)
    recurring_id = Column(Integer, ForeignKey("recurring_items.id", ondelete="CASCADE"), nullable=False, index=True)
    period = Column(String(20), nullable=False, index=True)  # YYYY-MM or YYYY-MM-DD
    reason = Column(String(255), nullable=True)
    created_at = Column(DateTime, default=datetime.utcnow)

    recurring_item = relationship("RecurringItem", back_populates="skips")


class Transaction(Base):
    __tablename__ = "transactions"

    id = Column(Integer, primary_key=True, index=True)
    description = Column(String(255), nullable=False)
    normalized_description = Column(String(255), nullable=True, index=True)
    external_id = Column(String(120), nullable=True, index=True)
    amount = Column(Float, nullable=False)
    date = Column(String(10), nullable=False, index=True)  # Format YYYY-MM-DD
    type = Column(String(20), nullable=False)  # 'INCOME' or 'EXPENSE'
    sub_type = Column(String(30), nullable=False, default="REGULAR")  # 'SALARY', 'ADVANCE', 'EXTRA', 'REGULAR'
    payment_method = Column(String(50), nullable=True, default="PIX")
    notes = Column(Text, nullable=True)
    categorization_source = Column(String(30), nullable=True, default="MANUAL")
    categorization_confidence = Column(Float, nullable=True)
    created_at = Column(DateTime, default=datetime.utcnow)

    category_id = Column(Integer, ForeignKey("categories.id", ondelete="SET NULL"), nullable=True)
    category = relationship("Category", back_populates="transactions")

    recurring_id = Column(Integer, ForeignKey("recurring_items.id", ondelete="SET NULL"), nullable=True, index=True)
    recurring_period = Column(String(20), nullable=True)
    recurring_item = relationship("RecurringItem", back_populates="transactions")


class Investment(Base):
    __tablename__ = "investments"

    id = Column(Integer, primary_key=True, index=True)
    name = Column(String(120), nullable=False, index=True)
    ticker = Column(String(30), nullable=True, index=True)
    asset_class = Column(String(40), nullable=False, default="FIXED_INCOME", index=True)
    institution = Column(String(100), nullable=True)
    operation_type = Column(String(20), nullable=False, default="BUY")  # 'BUY', 'SELL', 'DIVIDEND'
    date = Column(String(10), nullable=False, index=True)  # YYYY-MM-DD
    quantity = Column(Float, nullable=True)
    unit_price = Column(Float, nullable=True)
    amount = Column(Float, nullable=False)
    current_value = Column(Float, nullable=True)
    indexer = Column(String(60), nullable=True)
    maturity_date = Column(String(10), nullable=True)
    is_emergency_fund = Column(Boolean, default=False)
    notes = Column(Text, nullable=True)
    created_at = Column(DateTime, default=datetime.utcnow)
    updated_at = Column(DateTime, default=datetime.utcnow, onupdate=datetime.utcnow)
