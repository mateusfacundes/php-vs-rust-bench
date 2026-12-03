<?php

use App\Http\Controllers\BenchController;
use Illuminate\Support\Facades\Route;

// Mesmos endpoints e mesmo contrato da API Rust.
Route::get('/orders/{id}', [BenchController::class, 'show'])->whereNumber('id');
Route::get('/orders', [BenchController::class, 'index']);
Route::get('/reports/summary', [BenchController::class, 'summary']);
Route::get('/export.csv', [BenchController::class, 'export']);

// Só no Laravel: a mesma listagem usando Eloquent, pra comparar com o Query Builder.
Route::get('/eloquent/orders', [BenchController::class, 'eloquentIndex']);
